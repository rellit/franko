//! OAuth2-Tokens eines Kontos im Schlüsselbund (M13).
//!
//! - Das **Refresh-Token** ist der eigentliche Zugang und liegt als eigener Eintrag im
//!   Schlüsselbund (`<konto>:oauth2-refresh`).
//! - Das **Zugangs-Token** ist kurzlebig und nur zwischengespeichert (`<konto>:oauth2-access`,
//!   JSON mit Ablaufzeit), damit ein Neustart nicht jedes Mal den Anbieter fragt. Klappt das
//!   Speichern nicht (Windows begrenzt Einträge auf 1280 Zeichen, lange JWTs passen nicht), lebt
//!   es nur im Arbeitsspeicher.
//! - Ein **Client-Secret**, falls der Anbieter eins verlangt, liegt unter
//!   `<konto>:oauth2-client-secret` ([`load_provider`]).
//!
//! [`TokenStore`] erneuert das Zugangs-Token selbst, sobald es in weniger als
//! [`REFRESH_MARGIN`] abläuft, und ist die [`TokenSource`] für die Sync-Engine und den Versand.
//! Alle Schlüsselbund-Zugriffe laufen über `spawn_blocking`, nie im UI-Thread.

use std::fmt;
use std::sync::Arc;
use std::time::Duration;

use franko_core::account::{Account, AccountId};
use franko_core::credentials::{BoxFuture, TokenError, TokenSource};
use franko_core::i18n::tr;
use franko_core::secret::Secret;
use franko_secrets::{SecretError, SecretKey, SecretKind, SecretStore};
use zeroize::Zeroizing;

use crate::oauth::{self, OAuthClient, Provider, Tokens};

/// So lange vor dem Ablauf wird erneuert.
pub const REFRESH_MARGIN: Duration = Duration::from_secs(120);

/// Anbieterdaten eines Kontos: Einstellungen plus Client-Secret aus dem Schlüsselbund.
/// Blockiert (Schlüsselbund) – nicht im UI-Thread aufrufen.
pub fn load_provider(account: &Account, secrets: &dyn SecretStore) -> Result<Provider, LoadError> {
    let settings = account.oauth2.as_ref().ok_or(LoadError::NotConfigured)?;
    let client_secret = if settings.client_secret {
        secrets.get(&SecretKey::oauth2(
            account.id.clone(),
            SecretKind::OAuth2ClientSecret,
        ))?
    } else {
        None
    };
    let provider = Provider::from_settings(settings, client_secret);
    provider.check()?;
    Ok(provider)
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum LoadError {
    #[error("{}", tr("Für dieses Konto ist kein OAuth2-Anbieter eingerichtet"))]
    NotConfigured,
    #[error(transparent)]
    OAuth(#[from] oauth::Error),
    #[error(transparent)]
    Secrets(#[from] SecretError),
}

/// Tokens eines Kontos: Schlüsselbund plus Zwischenspeicher, erneuert bei Bedarf.
pub struct TokenStore {
    account: AccountId,
    account_name: String,
    provider: Provider,
    secrets: Arc<dyn SecretStore>,
    client: OAuthClient,
    /// Zuletzt bekannte Tokens; `None`, solange der Schlüsselbund noch nicht gelesen wurde.
    /// Die Sperre gilt über die Erneuerung hinweg, damit IMAP und SMTP nicht doppelt erneuern.
    cache: tokio::sync::Mutex<Option<Tokens>>,
}

impl fmt::Debug for TokenStore {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TokenStore")
            .field("account", &self.account)
            .field("token_url", &self.provider.token_url)
            .finish_non_exhaustive()
    }
}

impl TokenStore {
    pub fn new(
        account: AccountId,
        account_name: impl Into<String>,
        provider: Provider,
        secrets: Arc<dyn SecretStore>,
    ) -> Result<Self, oauth::Error> {
        provider.check()?;
        Ok(Self {
            account,
            account_name: account_name.into(),
            provider,
            secrets,
            client: OAuthClient::new()?,
            cache: tokio::sync::Mutex::new(None),
        })
    }

    pub fn provider(&self) -> &Provider {
        &self.provider
    }

    /// Speichert Tokens nach der Anmeldung im Browser ([`oauth::Authorization::finish`]).
    /// Ohne Refresh-Token gilt der Zugang nur, bis das Zugangs-Token abläuft.
    pub async fn save(&self, tokens: Tokens) -> Result<(), SecretError> {
        let mut cache = self.cache.lock().await;
        self.persist(&tokens, true).await?;
        *cache = Some(tokens);
        Ok(())
    }

    /// Entfernt alle Tokens (Konto entfernt oder Freigabe zurückgezogen).
    pub async fn forget(&self) -> Result<(), SecretError> {
        let mut cache = self.cache.lock().await;
        *cache = None;
        let (secrets, account) = (self.secrets.clone(), self.account.clone());
        blocking(move || {
            secrets.delete(&SecretKey::oauth2(
                account.clone(),
                SecretKind::OAuth2Access,
            ))?;
            secrets.delete(&SecretKey::oauth2(account, SecretKind::OAuth2Refresh))
        })
        .await
    }

    /// Gibt es ein Refresh-Token (also einen dauerhaften Zugang)?
    pub async fn has_refresh_token(&self) -> Result<bool, SecretError> {
        let mut cache = self.cache.lock().await;
        if cache.is_none() {
            *cache = self.load().await?;
        }
        Ok(cache.as_ref().is_some_and(|t| t.refresh.is_some()))
    }

    async fn token(&self, force: bool) -> Result<Secret, TokenError> {
        let mut cache = self.cache.lock().await;
        if cache.is_none() {
            *cache = self
                .load()
                .await
                .map_err(|e| TokenError::Unavailable(e.to_string()))?;
        }
        let now = oauth::now();
        if let Some(tokens) = cache.as_ref()
            && !force
            && !tokens.access.is_empty()
            && !tokens.expiring(now, REFRESH_MARGIN)
        {
            return Ok(tokens.access.clone());
        }
        let refresh = cache
            .as_ref()
            .and_then(|t| t.refresh.clone())
            .ok_or_else(|| TokenError::Reauthorize(oauth::Error::NoRefreshToken.to_string()))?;
        let fresh = match self.client.refresh(&self.provider, &refresh).await {
            Ok(t) => t,
            Err(e) if e.needs_user() => {
                tracing::warn!(konto = %self.account, "OAuth2-Erneuerung abgelehnt");
                return Err(TokenError::Reauthorize(e.to_string()));
            }
            Err(e) => return Err(TokenError::Unavailable(e.to_string())),
        };
        // Hat der Anbieter ein neues Refresh-Token ausgegeben, muss es in den Schlüsselbund –
        // das alte gilt dann oft nicht mehr. Scheitert das, bleibt es für diese Sitzung im
        // Speicher.
        let rotated = fresh.refresh != Some(refresh);
        if let Err(e) = self.persist(&fresh, rotated).await {
            tracing::warn!(error = %e, "Erneuertes OAuth2-Token nicht gespeichert");
        }
        let access = fresh.access.clone();
        *cache = Some(fresh);
        Ok(access)
    }

    /// Liest Refresh-Token und zwischengespeichertes Zugangs-Token.
    async fn load(&self) -> Result<Option<Tokens>, SecretError> {
        let (secrets, account) = (self.secrets.clone(), self.account.clone());
        let (refresh, access) = blocking(move || {
            let refresh = secrets.get(&SecretKey::oauth2(
                account.clone(),
                SecretKind::OAuth2Refresh,
            ))?;
            // Der Zwischenspeicher ist entbehrlich: Fehler zählen als „leer“.
            let access = secrets
                .get(&SecretKey::oauth2(account, SecretKind::OAuth2Access))
                .ok()
                .flatten();
            Ok((refresh, access))
        })
        .await?;
        let (access, expires_at) = access
            .as_ref()
            .and_then(|a| parse_access(a.expose()))
            .unwrap_or_else(|| (Secret::default(), Some(0)));
        if refresh.is_none() && access.is_empty() {
            return Ok(None);
        }
        Ok(Some(Tokens {
            access,
            refresh,
            expires_at,
        }))
    }

    /// Schreibt das Zugangs-Token (Fehler egal) und – mit `refresh` – das Refresh-Token.
    async fn persist(&self, tokens: &Tokens, refresh: bool) -> Result<(), SecretError> {
        let (secrets, account, name) = (
            self.secrets.clone(),
            self.account.clone(),
            self.account_name.clone(),
        );
        let access = access_entry(tokens);
        let new_refresh = refresh.then(|| tokens.refresh.clone()).flatten();
        blocking(move || {
            if let Err(e) = secrets.set(
                &SecretKey::oauth2(account.clone(), SecretKind::OAuth2Access),
                &name,
                &access,
            ) {
                tracing::info!(error = %e, "OAuth2-Zugangs-Token nur im Arbeitsspeicher");
            }
            match new_refresh {
                Some(r) => secrets.set(
                    &SecretKey::oauth2(account, SecretKind::OAuth2Refresh),
                    &name,
                    &r,
                ),
                None => Ok(()),
            }
        })
        .await
    }
}

impl TokenSource for TokenStore {
    fn access_token(&self, force: bool) -> BoxFuture<'_, Result<Secret, TokenError>> {
        Box::pin(self.token(force))
    }
}

/// Eintrag für den Zwischenspeicher: `{"access_token": …, "expires_at": …}`.
fn access_entry(tokens: &Tokens) -> Secret {
    let json = Zeroizing::new(
        serde_json::json!({
            "access_token": tokens.access.expose(),
            "expires_at": tokens.expires_at,
        })
        .to_string(),
    );
    Secret::new(json.as_str())
}

fn parse_access(json: &str) -> Option<(Secret, Option<u64>)> {
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    let access = v.get("access_token")?.as_str()?;
    let expires = v.get("expires_at").and_then(serde_json::Value::as_u64);
    Some((Secret::new(access), expires))
}

/// Schlüsselbund-Zugriff abseits der Laufzeit-Threads.
async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> Result<T, SecretError> + Send + 'static,
) -> Result<T, SecretError> {
    tokio::task::spawn_blocking(f)
        .await
        .map_err(|_| SecretError::Platform(tr("Hintergrundaufgabe abgebrochen").into()))?
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn access_cache_round_trip() {
        let t = Tokens {
            access: Secret::new("A\"b"),
            refresh: None,
            expires_at: Some(42),
        };
        let entry = access_entry(&t);
        let (access, expires) = parse_access(entry.expose()).unwrap();
        assert_eq!((access.expose(), expires), ("A\"b", Some(42)));
        assert_eq!(parse_access("kaputt"), None);
        let none = access_entry(&Tokens {
            expires_at: None,
            ..t
        });
        assert_eq!(parse_access(none.expose()).unwrap().1, None);
    }
}
