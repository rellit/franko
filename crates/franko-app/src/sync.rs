//! Anbindung der Sync-Engines an die Oberfläche: Cache öffnen, je Konto eine Engine starten, ihre
//! Ereignisse als Nachrichten weiterreichen, Ordner aus dem Cache laden. Alles davon läuft
//! außerhalb des UI-Threads; die Oberfläche liest nur, was im Cache steht.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use franko_core::account::{AccountId, Protocol};
use franko_core::secret::Secret;
use franko_imap::sync::{self, EngineConfig, EngineHandle, Event, PushMode};
use franko_secrets::{SecretKey, SecretStore};
use franko_store::{Folder, Store};
use iced::Task;

use crate::app::Message;

/// Wo der Cache liegt.
#[derive(Debug, Clone)]
pub enum CacheLocation {
    /// Datenbank im Datenverzeichnis, Inhalte im Cache-Verzeichnis.
    Disk { data: PathBuf, cache: PathBuf },
    /// Nur im Arbeitsspeicher (Tests).
    Memory,
    /// Kein Cache und kein Abgleich (Tests anderer Bereiche, Startzeit-Messung ohne Konten).
    Off,
}

/// Verbindungszustand eines Kontos, wie die Ordnerleiste ihn zeigt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SyncStatus {
    Connecting,
    /// Angemeldet, der erste Abgleich läuft noch.
    Syncing,
    Online(PushMode),
    Offline {
        reason: String,
        retry_in: Duration,
    },
    AuthRejected,
    Untrusted,
    NoPassword,
}

impl SyncStatus {
    /// Kurzer Hinweis unter dem Kontonamen; `true` = Problem (Warnfarbe). Online: nichts.
    pub fn note(&self) -> Option<(&'static str, bool)> {
        match self {
            Self::Online(_) => None,
            Self::Connecting => Some((franko_core::i18n::tr("Verbinde …"), false)),
            Self::Syncing => Some((franko_core::i18n::tr("Synchronisiere …"), false)),
            Self::Offline { .. } => Some((
                franko_core::i18n::tr("Offline – Franko versucht es weiter"),
                true,
            )),
            Self::AuthRejected => Some((franko_core::i18n::tr("Anmeldung abgelehnt"), true)),
            Self::Untrusted => Some((
                franko_core::i18n::tr("Zertifikat nicht vertrauenswürdig"),
                true,
            )),
            Self::NoPassword => Some((franko_core::i18n::tr("Kein Passwort gespeichert"), true)),
        }
    }

    /// Kann der Nutzer hier ein Passwort eingeben?
    pub fn wants_password(&self) -> bool {
        matches!(self, Self::AuthRejected | Self::NoPassword)
    }
}

/// Was eine Engine an die Oberfläche meldet.
#[derive(Debug, Clone)]
pub enum SyncUpdate {
    Started(EngineHandle),
    Event(Event),
    Stopped,
}

/// Öffnet den Cache (blockierend, daher im Hintergrund).
pub async fn open_store(location: CacheLocation) -> Result<Arc<Store>, String> {
    let open = move || match location {
        CacheLocation::Disk { data, cache } => Store::open_split(&data, &cache.join("blobs")),
        CacheLocation::Memory | CacheLocation::Off => Store::open_in_memory(),
    };
    match tokio::task::spawn_blocking(open).await {
        Ok(Ok(store)) => Ok(Arc::new(store)),
        Ok(Err(e)) => Err(e.to_string()),
        Err(e) => Err(e.to_string()),
    }
}

/// Führt eine blockierende Arbeit (Cache, Dateien) außerhalb des UI-Threads aus.
pub async fn blocking<T: Send + 'static>(
    job: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tokio::task::spawn_blocking(job)
        .await
        .map_err(|e| e.to_string())?
}

/// Ordner eines Kontos aus dem Cache.
pub async fn load_folders(store: Arc<Store>, account: AccountId) -> Result<Vec<Folder>, String> {
    match tokio::task::spawn_blocking(move || store.folders(&account)).await {
        Ok(Ok(folders)) => Ok(folders),
        Ok(Err(e)) => Err(e.to_string()),
        Err(e) => Err(e.to_string()),
    }
}

/// IMAP-Passwort aus dem Schlüsselbund (blockierend, daher im Hintergrund).
pub async fn load_password(
    secrets: Arc<dyn SecretStore>,
    account: AccountId,
) -> Result<Option<Secret>, String> {
    let key = SecretKey::new(account, Protocol::Imap);
    match tokio::task::spawn_blocking(move || secrets.get(&key)).await {
        Ok(Ok(secret)) => Ok(secret),
        Ok(Err(e)) => Err(e.to_string()),
        Err(e) => Err(e.to_string()),
    }
}

/// Speichert Passwörter (blockierend, daher im Hintergrund).
pub async fn store_password(
    secrets: Arc<dyn SecretStore>,
    keys: Vec<SecretKey>,
    label: String,
    secret: Secret,
) -> Result<(), String> {
    let job = move || {
        keys.iter()
            .try_for_each(|key| secrets.set(key, &label, &secret))
    };
    match tokio::task::spawn_blocking(job).await {
        Ok(Ok(())) => Ok(()),
        Ok(Err(e)) => Err(e.to_string()),
        Err(e) => Err(e.to_string()),
    }
}

enum Run {
    Start(Box<EngineConfig>),
    Running(tokio::sync::mpsc::UnboundedReceiver<Event>),
    Done,
}

/// Startet eine Engine; ihre Ereignisse kommen als [`Message::Sync`] an, bis sie endet.
pub fn engine_task(cfg: EngineConfig) -> Task<Message> {
    let account = cfg.account.clone();
    let stream = iced::futures::stream::unfold(Run::Start(Box::new(cfg)), |state| async move {
        match state {
            Run::Start(cfg) => {
                // Läuft im Executor (Tokio), daher hier und nicht im UI-Thread.
                let (handle, events) = sync::spawn(*cfg);
                Some((SyncUpdate::Started(handle), Run::Running(events)))
            }
            Run::Running(mut events) => match events.recv().await {
                Some(e) => Some((SyncUpdate::Event(e), Run::Running(events))),
                None => Some((SyncUpdate::Stopped, Run::Done)),
            },
            Run::Done => None,
        }
    });
    Task::run(stream, move |update| Message::Sync(account.clone(), update))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notes() {
        assert_eq!(SyncStatus::Online(PushMode::Idle).note(), None);
        assert_eq!(
            SyncStatus::Offline {
                reason: "x".into(),
                retry_in: Duration::from_secs(5)
            }
            .note(),
            Some(("Offline – Franko versucht es weiter", true))
        );
        assert!(SyncStatus::AuthRejected.wants_password());
        assert!(!SyncStatus::Connecting.wants_password());
        assert_eq!(
            SyncStatus::Syncing.note(),
            Some(("Synchronisiere …", false))
        );
    }
}
