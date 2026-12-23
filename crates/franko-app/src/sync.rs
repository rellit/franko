//! Anbindung der Sync-Engines an die Oberfläche: Cache öffnen, je Konto eine Engine starten, ihre
//! Ereignisse als Nachrichten weiterreichen, Ordner aus dem Cache laden. Alles davon läuft
//! außerhalb des UI-Threads; die Oberfläche liest nur, was im Cache steht.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use franko_core::account::AccountId;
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
    /// OAuth2: Die Freigabe ist abgelaufen oder widerrufen, Anmeldung im Browser nötig (M13).
    SignIn,
    /// Zugangsdaten nicht lesbar (Schlüsselbund, Zertifikatsdatei); der Text nennt den Grund.
    NoAccess(String),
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
            Self::SignIn => Some((franko_core::i18n::tr("Anmeldung im Browser nötig"), true)),
            Self::NoAccess(_) => Some((franko_core::i18n::tr("Zugangsdaten nicht lesbar"), true)),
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

type Job = Box<dyn FnOnce() + Send>;

/// Schreibt Änderungen der Oberfläche (Aktionen, Gelesen, Rückgängig) in den Cache und die
/// Warteschlange – nacheinander, in der Reihenfolge, in der der Nutzer sie auslöst.
///
/// Einzeln über [`blocking`] könnten zwei schnelle Aktionen vertauscht ankommen. Markieren gilt
/// für den Cache als Verschieben in den eigenen Ordner; käme es nach dem Löschen an, holte es die
/// gelöschte Mail als „Rückgängig“ zurück (`Store::queue_move`). Ebenso käme ein schnelles
/// Rückgängig sonst vor der Aktion an, die es aufheben soll.
#[derive(Clone)]
pub struct Writer {
    jobs: std::sync::mpsc::Sender<Job>,
}

impl Writer {
    pub fn new() -> Self {
        let (jobs, queue) = std::sync::mpsc::channel::<Job>();
        let started = std::thread::Builder::new()
            .name("franko-cache-writer".into())
            .spawn(move || {
                // Endet, wenn die App (der letzte Sender) weg ist.
                for job in queue {
                    // Ein Fehler in einem Auftrag darf die folgenden nicht aufhalten; sein
                    // Ergebnis fehlt dann (siehe `write`).
                    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(job));
                }
            });
        if let Err(e) = started {
            tracing::error!(error = %e, "Schreiber für den Cache nicht gestartet");
        }
        Self { jobs }
    }

    /// Reiht `job` sofort ein – die Reihenfolge entsteht beim Aufruf (im `update` der App), nicht
    /// erst, wenn die Task läuft – und liefert sein Ergebnis.
    pub fn write<T: Send + 'static>(
        &self,
        job: impl FnOnce() -> Result<T, String> + Send + 'static,
    ) -> impl Future<Output = Result<T, String>> + Send + 'static {
        let (done, result) = tokio::sync::oneshot::channel();
        let queued = self.jobs.send(Box::new(move || {
            let _ = done.send(job());
        }));
        async move {
            let gone = || "Schreiber für den Cache beendet".to_owned();
            queued.map_err(|_| gone())?;
            result.await.map_err(|_| gone())?
        }
    }
}

impl Default for Writer {
    fn default() -> Self {
        Self::new()
    }
}

/// Ordner eines Kontos aus dem Cache.
pub async fn load_folders(store: Arc<Store>, account: AccountId) -> Result<Vec<Folder>, String> {
    match tokio::task::spawn_blocking(move || store.folders(&account)).await {
        Ok(Ok(folders)) => Ok(folders),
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

    /// Ein langsamer erster Auftrag wird nicht überholt (Markieren, dann sofort Löschen).
    #[test]
    fn writes_run_in_the_order_they_were_issued() {
        let writer = Writer::new();
        let order = Arc::new(std::sync::Mutex::new(Vec::new()));
        let o = order.clone();
        let first = writer.write(move || {
            std::thread::sleep(Duration::from_millis(100));
            o.lock().unwrap().push("markieren");
            Ok(1)
        });
        let o = order.clone();
        let second = writer.write(move || {
            o.lock().unwrap().push("löschen");
            Ok(2)
        });
        let rt = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        // Das zweite Ergebnis zuerst abwarten: Es kommt trotzdem erst nach dem ersten.
        assert_eq!(rt.block_on(second), Ok(2));
        assert_eq!(*order.lock().unwrap(), ["markieren", "löschen"]);
        assert_eq!(rt.block_on(first), Ok(1));
    }

    /// Ein abgestürzter Auftrag meldet einen Fehler; die folgenden laufen weiter.
    #[test]
    fn a_failing_write_does_not_stop_the_next() {
        let writer = Writer::new();
        let broken = writer.write::<()>(|| panic!("absichtlich"));
        let next = writer.write(|| Ok("weiter"));
        let rt = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        assert!(rt.block_on(broken).is_err());
        assert_eq!(rt.block_on(next), Ok("weiter"));
    }
}
