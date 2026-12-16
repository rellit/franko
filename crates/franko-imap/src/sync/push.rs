//! Push über eine eigene Verbindung: IDLE auf dem Posteingang, mit NOTIFY (RFC 5465) zusätzlich
//! Änderungen aller eigenen Ordner. Meldet nur, *dass* sich etwas geändert hat; abgeglichen wird
//! über die Arbeitsverbindung.

use std::time::Duration;

use franko_core::secret::Secret;
use tokio::sync::mpsc::UnboundedSender;
use tokio::time::Instant;

use super::connect;
use crate::command::Command;
use crate::error::ImapError;
use crate::proto::{self, Change, SelectInfo};
use crate::response::{Kind, Response};
use crate::session::ImapConfig;

/// Meldung der Push-Verbindung an die Engine.
#[derive(Debug)]
pub(crate) enum Trigger {
    Folder(String),
    FolderList,
    /// NOTIFY ist aktiv (alle Ordner kommen per Push).
    NotifyActive,
    /// Stand des Posteingangs beim Start der Überwachung.
    Watching(SelectInfo),
    Failed(ImapError),
}

const NOTIFY_SET: &str = "SET (selected (MessageNew MessageExpunge FlagChange)) \
     (personal (MessageNew MessageExpunge FlagChange))";

pub(crate) async fn run(
    imap: ImapConfig,
    password: Secret,
    notify: bool,
    restart: Duration,
    tx: UnboundedSender<Trigger>,
) {
    if let Err(e) = watch(&imap, &password, notify, restart, &tx).await {
        let _ = tx.send(Trigger::Failed(e));
    }
}

fn forward(r: &Response, tx: &UnboundedSender<Trigger>) {
    let trigger = match proto::change(r) {
        Some(Change::Selected) => Trigger::Folder("INBOX".into()),
        Some(Change::Folder(name)) => Trigger::Folder(name),
        Some(Change::FolderList) => Trigger::FolderList,
        None => return,
    };
    let _ = tx.send(trigger);
}

async fn watch(
    imap: &ImapConfig,
    password: &Secret,
    notify: bool,
    restart: Duration,
    tx: &UnboundedSender<Trigger>,
) -> Result<(), ImapError> {
    let (mut s, _) = connect(imap, password).await?;
    if notify {
        // NOTIFY vor dem EXAMINE, damit „selected“ gleich für den Posteingang gilt.
        let done = s.run(Command::new("NOTIFY").raw(NOTIFY_SET)).await?;
        if done.status.status == crate::Status::Ok {
            let _ = tx.send(Trigger::NotifyActive);
        } else {
            tracing::info!("NOTIFY abgelehnt, andere Ordner werden abgefragt");
        }
    }
    let mut info = SelectInfo::default();
    s.run_each_ok(Command::new("EXAMINE").astring("INBOX"), |r| {
        info.note(&r);
    })
    .await?;
    // Was zwischen dem Abgleich und diesem EXAMINE ankam, meldet IDLE nicht mehr.
    let _ = tx.send(Trigger::Watching(info));
    loop {
        let tag = s.idle_begin(|r| forward(&r, tx)).await?;
        let deadline = Instant::now() + restart;
        let mut ended_by_server = false;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                break;
            }
            let Some(r) = s.idle_wait(left).await? else {
                break;
            };
            match r.kind() {
                Kind::Tagged(t) if t == tag => {
                    // Der Server hat IDLE selbst beendet; einfach neu beginnen.
                    ended_by_server = true;
                    break;
                }
                Kind::Tagged(_) => {
                    return Err(ImapError::Protocol(
                        franko_core::i18n::tr("fremdes Tag im IDLE").into(),
                    ));
                }
                _ => forward(&r, tx),
            }
        }
        if !ended_by_server {
            s.idle_end(&tag, |r| forward(&r, tx)).await?;
        }
    }
}
