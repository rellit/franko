//! Gemeinsame Helfer der Sync-Tests (Mock-Server und Dovecot).
#![allow(dead_code, clippy::unwrap_used, clippy::expect_used)]

use std::sync::Arc;
use std::time::{Duration, Instant};

use franko_core::account::{AccountId, SyncScope};
use franko_core::secret::Secret;
use franko_imap::ImapConfig;
use franko_imap::sync::{self, EngineCommand, EngineConfig, EngineHandle, Event};
use franko_store::{Folder, Store};
use tokio::sync::mpsc::UnboundedReceiver;

pub const PW: &str = "franko-test";

pub fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64
}

pub fn account() -> AccountId {
    AccountId::from_random([7; 8])
}

pub fn scope(max_connections: u32, poll_interval_secs: u32) -> SyncScope {
    SyncScope {
        prefetch_days: 30,
        poll_interval_secs,
        max_connections,
    }
}

/// Engine-Einstellungen der Tests (kurze Pausen zwischen Versuchen).
pub fn config(
    imap: ImapConfig,
    password: &str,
    store: &Arc<Store>,
    scope: SyncScope,
) -> EngineConfig {
    EngineConfig {
        account: account(),
        imap,
        password: Secret::new(password),
        tokens: None,
        store: store.clone(),
        scope,
        retry: (Duration::from_millis(100), Duration::from_millis(400)),
        idle_restart: Duration::from_secs(25 * 60),
        keepalive: Duration::from_secs(600),
    }
}

pub struct Engine {
    pub handle: EngineHandle,
    pub events: UnboundedReceiver<Event>,
}

impl Engine {
    pub fn spawn(imap: ImapConfig, password: &str, store: &Arc<Store>, scope: SyncScope) -> Self {
        Self::spawn_cfg(config(imap, password, store, scope))
    }

    pub fn spawn_cfg(cfg: EngineConfig) -> Self {
        let (handle, events) = sync::spawn(cfg);
        Self { handle, events }
    }

    /// Wartet auf ein Ereignis; andere werden übergangen.
    pub async fn until(&mut self, secs: u64, what: impl Fn(&Event) -> bool) -> Event {
        tokio::time::timeout(Duration::from_secs(secs), async {
            loop {
                let e = self.events.recv().await.expect("Engine läuft");
                if what(&e) {
                    return e;
                }
            }
        })
        .await
        .expect("Ereignis kam nicht rechtzeitig")
    }

    pub async fn synced(&mut self) {
        self.until(10, |e| matches!(e, Event::Idle)).await;
    }

    pub async fn stop(mut self) {
        self.handle.send(EngineCommand::Shutdown);
        // Der Kanal schließt, wenn die Engine fertig ist.
        let _ = tokio::time::timeout(Duration::from_secs(5), async {
            while self.events.recv().await.is_some() {}
        })
        .await;
    }
}

pub fn folder(store: &Store, name: &str) -> Folder {
    find_folder(store, name).unwrap_or_else(|| panic!("Ordner {name} fehlt"))
}

/// Ordner, falls schon (oder noch) im Cache – für Wartebedingungen.
pub fn find_folder(store: &Store, name: &str) -> Option<Folder> {
    store
        .folders(&account())
        .unwrap()
        .into_iter()
        .find(|f| f.info.name == name)
}

/// Wartet, bis `check` stimmt; liefert die Wartezeit.
pub async fn eventually(secs: u64, check: impl Fn() -> bool) -> Duration {
    let start = Instant::now();
    while !check() {
        assert!(
            start.elapsed() < Duration::from_secs(secs),
            "Bedingung nach {secs} s nicht erfüllt"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    start.elapsed()
}

pub fn subjects(store: &Store, name: &str) -> Vec<String> {
    let mut s: Vec<String> = store
        .messages(folder(store, name).id, 0, 100_000)
        .unwrap()
        .into_iter()
        .filter_map(|m| m.subject)
        .collect();
    s.sort();
    s
}
