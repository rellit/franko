//! Sync-Engine: ein Tokio-Task je Konto gleicht Server und Cache ab.
//!
//! - **Verbindungen:** eine Arbeitsverbindung für Abgleich und Aktionen, dazu – wenn erlaubt
//!   (`max_connections` ≥ 2) und der Server IDLE kann – eine Push-Verbindung. Mehr nie.
//! - **Ablauf:** verbinden, Warteschlange abspielen, Ordnerliste und alle abonnierten Ordner
//!   abgleichen, Inhalte jüngerer Mails vorab laden; danach auf Push, Befehle oder das
//!   Abfrageintervall warten.
//! - **Fehler:** Netzfehler führen zu „offline“ und einem neuen Versuch mit wachsender Pause.
//!   Abgelehnte Anmeldung oder ein unbekanntes Zertifikat brauchen den Nutzer; die Engine wartet
//!   dann auf einen Befehl.
//!
//! Die Oberfläche bekommt [`Event`]s und liest selbst aus dem Cache.

mod folder;
mod push;
mod queue;
mod search;

use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::Duration;

use franko_core::account::{Account, AccountId, SyncScope};
use franko_core::secret::Secret;
use franko_net::{CertInfo, NetError};
use franko_store::{FolderId, Store, StoreError};
use tokio::sync::mpsc::{self, UnboundedReceiver, UnboundedSender};
use tokio::time::Instant;

use crate::command::Command;
use crate::error::ImapError;
use crate::session::{ImapConfig, Session};
use push::Trigger;

pub use folder::PREFETCH_MAX_SIZE;

/// Fehler des Abgleichs.
#[derive(Debug, thiserror::Error)]
pub enum SyncError {
    #[error(transparent)]
    Imap(#[from] ImapError),
    #[error(transparent)]
    Store(#[from] StoreError),
}

/// Alles, was die Engine für ein Konto braucht.
#[derive(Debug, Clone)]
pub struct EngineConfig {
    pub account: AccountId,
    pub imap: ImapConfig,
    pub password: Secret,
    pub store: Arc<Store>,
    pub scope: SyncScope,
    /// Pause nach einem Verbindungsfehler: erste und höchste.
    pub retry: (Duration, Duration),
    /// Nach dieser Zeit beginnt IDLE neu (Server beenden es spätestens nach 30 Minuten).
    pub idle_restart: Duration,
    /// So lange darf die Arbeitsverbindung ohne Befehl bleiben (NOOP hält sie offen).
    pub keepalive: Duration,
}

impl EngineConfig {
    pub fn new(account: &Account, password: Secret, store: Arc<Store>) -> Self {
        Self {
            account: account.id.clone(),
            imap: ImapConfig::from_server(&account.imap),
            password,
            store,
            scope: account.sync.clone(),
            retry: (Duration::from_secs(5), Duration::from_secs(300)),
            idle_restart: Duration::from_secs(25 * 60),
            keepalive: Duration::from_secs(10 * 60),
        }
    }
}

/// Wie neue Mails ankommen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PushMode {
    /// NOTIFY: alle Ordner per Push.
    Notify,
    /// IDLE auf dem Posteingang, andere Ordner im Intervall.
    Idle,
    /// Nur Abfrage im Intervall.
    Poll,
}

/// Was der Nutzer klären muss.
#[derive(Debug, Clone)]
pub enum Attention {
    /// „Anmeldung abgelehnt“ (mit Servertext).
    AuthRejected(String),
    /// Das Serverzertifikat ist nicht vertrauenswürdig.
    Untrusted(Box<CertInfo>),
}

/// Meldungen an die Oberfläche.
#[derive(Debug, Clone)]
pub enum Event {
    Connecting,
    /// Verbunden, erster Abgleich der Ordner fertig.
    Online(PushMode),
    /// Keine Verbindung; nächster Versuch nach `retry_in`.
    Offline {
        reason: String,
        retry_in: Duration,
    },
    NeedsAttention(Attention),
    FoldersChanged,
    FolderSynced(FolderId),
    /// Der Inhalt einer Mail liegt jetzt im Cache (nach [`EngineCommand::FetchBody`]).
    BodyLoaded(FolderId, u32),
    /// Die Mail gibt es am Server nicht mehr.
    BodyMissing(FolderId, u32),
    /// Abgleich samt Vorabladen fertig, die Engine wartet.
    Idle,
    /// Fähigkeiten des Servers (nach jeder Anmeldung).
    Features(Features),
}

/// Befehle an die Engine.
#[derive(Debug)]
pub enum EngineCommand {
    /// Sofort alles abgleichen (oder sofort neu verbinden).
    SyncNow,
    /// Neue Einträge in der Warteschlange.
    QueueChanged,
    /// Neues Passwort (nach „Anmeldung abgelehnt“).
    SetPassword(Secret),
    /// Inhalt einer Mail sofort holen; offline wird er nach dem Verbinden geholt.
    FetchBody(FolderId, u32),
    /// Server-Suche in einem Ordner (M09); Antwort: UIDs der Treffer.
    Search {
        folder: String,
        criteria: Vec<franko_store::search::Criterion>,
        reply: tokio::sync::oneshot::Sender<Result<Vec<u32>, String>>,
    },
    Shutdown,
}

/// Griff auf eine laufende Engine.
#[derive(Debug, Clone)]
pub struct EngineHandle {
    tx: UnboundedSender<EngineCommand>,
}

impl EngineHandle {
    pub fn send(&self, cmd: EngineCommand) {
        let _ = self.tx.send(cmd);
    }
}

/// Startet die Engine als Task (braucht eine laufende Tokio-Laufzeit).
pub fn spawn(cfg: EngineConfig) -> (EngineHandle, UnboundedReceiver<Event>) {
    let (cmd_tx, cmd_rx) = mpsc::unbounded_channel();
    let (ev_tx, ev_rx) = mpsc::unbounded_channel();
    tokio::spawn(run(cfg, cmd_rx, ev_tx));
    (EngineHandle { tx: cmd_tx }, ev_rx)
}

/// Fähigkeiten, die der Abgleich nutzt.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Caps {
    pub condstore: bool,
    pub qresync: bool,
    pub idle: bool,
    pub notify: bool,
    pub list_extended: bool,
    pub special_use: bool,
    /// METADATA (RFC 5464): Sonderordner am Server setzen.
    pub metadata: bool,
    /// MOVE (RFC 6851, in IMAP4rev2 enthalten).
    pub move_: bool,
    /// UIDPLUS (RFC 4315): `UID EXPUNGE`, `COPYUID`.
    pub uidplus: bool,
    /// ESEARCH (RFC 4731): Treffer als Bereich statt als lange Liste.
    pub esearch: bool,
}

/// Was der Server kann und die Oberfläche anbieten darf.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Features {
    /// Sonderordner am Server markieren (METADATA, `/private/specialuse`).
    pub mark_special_use: bool,
}

/// Verbindet, meldet an und schaltet QRESYNC ein, wenn möglich.
pub(crate) async fn connect(
    cfg: &ImapConfig,
    password: &Secret,
) -> Result<(Session, Caps), ImapError> {
    let mut s = Session::connect(cfg).await?;
    s.login(&cfg.username, password, cfg.auth, cfg.plaintext_confirmed)
        .await?;
    let c = s.capabilities().clone();
    let mut caps = Caps {
        condstore: c.has("CONDSTORE") || c.has("QRESYNC"),
        qresync: false,
        idle: c.has("IDLE"),
        notify: c.has("NOTIFY"),
        list_extended: c.has("LIST-EXTENDED"),
        special_use: c.has("SPECIAL-USE"),
        metadata: c.has("METADATA"),
        move_: c.has("MOVE") || c.has("IMAP4rev2"),
        uidplus: c.has("UIDPLUS") || c.has("IMAP4rev2"),
        esearch: c.has("ESEARCH") || c.has("IMAP4rev2"),
    };
    if c.has("QRESYNC") && c.has("ENABLE") {
        let done = s.run(Command::new("ENABLE").raw("QRESYNC")).await?;
        caps.qresync = done.untagged.iter().any(|r| {
            let line = String::from_utf8_lossy(r.bytes()).to_ascii_uppercase();
            line.starts_with("* ENABLED") && line.contains("QRESYNC")
        });
    }
    Ok((s, caps))
}

fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

enum Wait {
    Shutdown,
    Retry,
}

/// Wartet bis `limit` oder bis ein Befehl kommt.
async fn wait(
    limit: Option<Duration>,
    commands: &mut UnboundedReceiver<EngineCommand>,
    cfg: &mut EngineConfig,
    wanted: &mut BTreeSet<(FolderId, u32)>,
) -> Wait {
    let sleep = async {
        match limit {
            Some(d) => tokio::time::sleep(d).await,
            None => std::future::pending().await,
        }
    };
    tokio::pin!(sleep);
    loop {
        tokio::select! {
            () = &mut sleep => return Wait::Retry,
            cmd = commands.recv() => match cmd {
                None | Some(EngineCommand::Shutdown) => return Wait::Shutdown,
                Some(EngineCommand::SetPassword(p)) => {
                    cfg.password = p;
                    return Wait::Retry;
                }
                Some(EngineCommand::SyncNow) => return Wait::Retry,
                Some(EngineCommand::QueueChanged) => {}
                Some(EngineCommand::FetchBody(folder, uid)) => {
                    wanted.insert((folder, uid));
                }
                Some(EngineCommand::Search { reply, .. }) => {
                    let _ = reply.send(Err("offline".into()));
                }
            },
        }
    }
}

/// Die Engine: verbindet, gleicht ab, wartet, verbindet neu – bis `Shutdown`.
pub async fn run(
    mut cfg: EngineConfig,
    mut commands: UnboundedReceiver<EngineCommand>,
    events: UnboundedSender<Event>,
) {
    let mut delay = cfg.retry.0;
    // Inhalte, die die Oberfläche offline angefordert hat.
    let mut wanted = BTreeSet::new();
    loop {
        let _ = events.send(Event::Connecting);
        let result = online(&mut cfg, &mut commands, &events, &mut delay, &mut wanted).await;
        let limit = match result {
            Ok(()) => return,
            Err(SyncError::Imap(ImapError::AuthRejected(text))) => {
                tracing::warn!(konto = %cfg.account, "Anmeldung abgelehnt, warte auf den Nutzer");
                let _ = events.send(Event::NeedsAttention(Attention::AuthRejected(text)));
                None
            }
            Err(SyncError::Imap(ImapError::Net(NetError::Untrusted(info)))) => {
                tracing::warn!(konto = %cfg.account, "Zertifikat nicht vertrauenswürdig");
                let _ = events.send(Event::NeedsAttention(Attention::Untrusted(info)));
                None
            }
            Err(e) => {
                tracing::info!(konto = %cfg.account, error = %e, "offline");
                let _ = events.send(Event::Offline {
                    reason: e.to_string(),
                    retry_in: delay,
                });
                let d = delay;
                delay = (delay * 2).min(cfg.retry.1);
                Some(d)
            }
        };
        if let Wait::Shutdown = wait(limit, &mut commands, &mut cfg, &mut wanted).await {
            return;
        }
    }
}

/// Eine Verbindungsphase. `Ok(())` heißt: beenden.
async fn online(
    cfg: &mut EngineConfig,
    commands: &mut UnboundedReceiver<EngineCommand>,
    events: &UnboundedSender<Event>,
    delay: &mut Duration,
    wanted: &mut BTreeSet<(FolderId, u32)>,
) -> Result<(), SyncError> {
    let store = cfg.store.clone();
    let (mut work, caps) = connect(&cfg.imap, &cfg.password).await?;
    tracing::info!(
        konto = %cfg.account,
        qresync = caps.qresync,
        condstore = caps.condstore,
        idle = caps.idle,
        notify = caps.notify,
        "verbunden"
    );

    // Erst die Warteschlange, dann der Abgleich: sonst überschriebe der Server-Stand die
    // Änderungen, die der Nutzer offline gemacht hat.
    let _ = events.send(Event::Features(Features {
        mark_special_use: caps.metadata,
    }));
    let replayed = queue::replay(&mut work, &store, &cfg.account, caps).await?;
    if replayed.folders && folder::sync_list(&mut work, &store, &cfg.account, caps).await? {
        let _ = events.send(Event::FoldersChanged);
    }
    // Wer gerade auf eine Mail wartet, bekommt sie vor dem Abgleich.
    while let Some((folder, uid)) = wanted.first().copied() {
        fetch_wanted(&mut work, &store, cfg, events, folder, uid).await?;
        wanted.remove(&(folder, uid));
    }
    full_sync(&mut work, &store, cfg, caps, events).await?;
    *delay = cfg.retry.0;

    // Push starten.
    let (push_tx, mut push_rx) = mpsc::unbounded_channel();
    let mut mode = PushMode::Poll;
    let push = if cfg.scope.max_connections >= 2 && caps.idle {
        mode = PushMode::Idle;
        Some(AbortOnDrop(tokio::spawn(push::run(
            cfg.imap.clone(),
            cfg.password.clone(),
            caps.notify,
            cfg.idle_restart,
            push_tx,
        ))))
    } else {
        drop(push_tx);
        None
    };
    let _ = events.send(Event::Online(mode));
    prefetch(&mut work, &store, cfg).await?;
    let _ = events.send(Event::Idle);

    let poll = Duration::from_secs(u64::from(cfg.scope.poll_interval_secs.max(1)));
    let mut last_poll = Instant::now();
    let mut last_command = Instant::now();
    loop {
        let next_poll = last_poll + poll;
        let next_keepalive = last_command + cfg.keepalive;
        let wake = if mode == PushMode::Notify {
            next_keepalive
        } else {
            next_poll.min(next_keepalive)
        };
        tokio::select! {
            cmd = commands.recv() => {
                last_command = Instant::now();
                match cmd {
                    None | Some(EngineCommand::Shutdown) => {
                        drop(push);
                        work.logout().await;
                        return Ok(());
                    }
                    Some(EngineCommand::SyncNow) => {
                        full_sync(&mut work, &store, cfg, caps, events).await?;
                        prefetch(&mut work, &store, cfg).await?;
                        last_poll = Instant::now();
                        let _ = events.send(Event::Idle);
                    }
                    Some(EngineCommand::QueueChanged) => {
                        let replayed = queue::replay(&mut work, &store, &cfg.account, caps).await?;
                        after_replay(&mut work, &store, cfg, caps, events, replayed).await?;
                    }
                    Some(EngineCommand::SetPassword(p)) => cfg.password = p,
                    Some(EngineCommand::FetchBody(folder, uid)) => {
                        wanted.insert((folder, uid));
                        fetch_wanted(&mut work, &store, cfg, events, folder, uid).await?;
                        wanted.remove(&(folder, uid));
                    }
                    Some(EngineCommand::Search { folder, criteria, reply }) => {
                        match search::search(&mut work, &folder, &criteria, caps).await {
                            Ok(uids) => {
                                let _ = reply.send(Ok(uids));
                            }
                            // Der Server lehnt ab (z. B. Zeichensatz): nur diese Suche scheitert.
                            Err(ImapError::Command { text, .. }) => {
                                let _ = reply.send(Err(text));
                            }
                            Err(e) => {
                                let _ = reply.send(Err(e.to_string()));
                                return Err(e.into());
                            }
                        }
                    }
                }
            }
            trigger = push_rx.recv(), if push.is_some() => {
                last_command = Instant::now();
                let mut folders = Vec::new();
                let mut list = false;
                let mut next = trigger;
                // Mehrere Meldungen auf einmal abarbeiten.
                loop {
                    match next {
                        Some(Trigger::Folder(name)) => {
                            if !folders.contains(&name) {
                                folders.push(name);
                            }
                        }
                        Some(Trigger::FolderList) => list = true,
                        Some(Trigger::NotifyActive) => mode = PushMode::Notify,
                        Some(Trigger::Watching(info)) => {
                            if inbox_differs(&store, &cfg.account, &info)? && !folders.iter().any(|f| franko_core::mailbox::is_inbox(f)) {
                                folders.push("INBOX".into());
                            }
                        }
                        Some(Trigger::Failed(e)) => return Err(e.into()),
                        None => return Err(ImapError::Closed.into()),
                    }
                    match push_rx.try_recv() {
                        Ok(t) => next = Some(t),
                        Err(_) => break,
                    }
                }
                if list && folder::sync_list(&mut work, &store, &cfg.account, caps).await? {
                    let _ = events.send(Event::FoldersChanged);
                }
                for name in folders {
                    sync_named(&mut work, &store, cfg, caps, events, &name).await?;
                }
            }
            () = tokio::time::sleep_until(wake) => {
                last_command = Instant::now();
                if mode != PushMode::Notify && Instant::now() >= next_poll {
                    last_poll = Instant::now();
                    poll_folders(&mut work, &store, cfg, caps, events, mode).await?;
                } else {
                    work.run_ok(Command::new("NOOP")).await?;
                }
            }
        }
    }
}

/// Holt einen angeforderten Inhalt und meldet das Ergebnis.
async fn fetch_wanted(
    s: &mut Session,
    store: &Store,
    cfg: &EngineConfig,
    events: &UnboundedSender<Event>,
    folder: FolderId,
    uid: u32,
) -> Result<(), SyncError> {
    if store.body(folder, uid)?.is_some() {
        let _ = events.send(Event::BodyLoaded(folder, uid));
        return Ok(());
    }
    let Some(f) = folder::synced_folders(store, &cfg.account)?
        .into_iter()
        .find(|f| f.id == folder)
    else {
        let _ = events.send(Event::BodyMissing(folder, uid));
        return Ok(());
    };
    let found = match folder::fetch_body(s, store, &f, uid).await {
        Ok(found) => found,
        // Ordner lässt sich gerade nicht öffnen: wie „nicht da“ behandeln.
        Err(SyncError::Imap(ImapError::Command { .. })) => false,
        Err(e) => return Err(e),
    };
    let _ = events.send(if found {
        Event::BodyLoaded(folder, uid)
    } else {
        Event::BodyMissing(folder, uid)
    });
    Ok(())
}

/// Bricht einen Task ab, sobald der Griff fällt.
struct AbortOnDrop(tokio::task::JoinHandle<()>);

impl Drop for AbortOnDrop {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// Weicht der Posteingang am Server vom Cache ab (UIDNEXT, HIGHESTMODSEQ, Anzahl)?
fn inbox_differs(
    store: &Store,
    account: &AccountId,
    info: &crate::proto::SelectInfo,
) -> Result<bool, SyncError> {
    let Some(inbox) = folder::synced_folders(store, account)?
        .into_iter()
        .find(|f| franko_core::mailbox::is_inbox(&f.info.name))
    else {
        return Ok(true);
    };
    let state = store.folder_state(inbox.id)?;
    Ok(state.uidvalidity != info.uidvalidity
        || state.uidnext != info.uidnext
        || (info.highestmodseq.is_some() && state.highestmodseq != info.highestmodseq)
        || inbox.total != info.exists)
}

async fn full_sync(
    s: &mut Session,
    store: &Store,
    cfg: &EngineConfig,
    caps: Caps,
    events: &UnboundedSender<Event>,
) -> Result<(), SyncError> {
    if folder::sync_list(s, store, &cfg.account, caps).await? {
        let _ = events.send(Event::FoldersChanged);
    }
    for f in folder::synced_folders(store, &cfg.account)? {
        sync_one(s, store, caps, events, &f).await?;
    }
    Ok(())
}

async fn sync_one(
    s: &mut Session,
    store: &Store,
    caps: Caps,
    events: &UnboundedSender<Event>,
    f: &franko_store::Folder,
) -> Result<(), SyncError> {
    match folder::sync_folder(s, store, f, caps, now()).await {
        Ok(_) => {
            let _ = events.send(Event::FolderSynced(f.id));
            Ok(())
        }
        // Ein Ordner, den der Server gerade nicht öffnen mag, hält die anderen nicht auf.
        Err(SyncError::Imap(ImapError::Command { command, .. })) => {
            tracing::warn!(ordner = f.id.0, %command, "Ordner übersprungen");
            Ok(())
        }
        Err(e) => Err(e),
    }
}

/// Nach dem Abspielen: Ordnerliste und berührte Ordner abgleichen, damit der Cache den Stand des
/// Servers zeigt (neue UIDs im Ziel, verschwundene im Quellordner).
async fn after_replay(
    s: &mut Session,
    store: &Store,
    cfg: &EngineConfig,
    caps: Caps,
    events: &UnboundedSender<Event>,
    replayed: queue::Replayed,
) -> Result<(), SyncError> {
    if replayed.folders && folder::sync_list(s, store, &cfg.account, caps).await? {
        let _ = events.send(Event::FoldersChanged);
    }
    for name in &replayed.touched {
        sync_named(s, store, cfg, caps, events, name).await?;
    }
    if replayed.done > 0 || !replayed.touched.is_empty() {
        let _ = events.send(Event::Idle);
    }
    Ok(())
}

async fn sync_named(
    s: &mut Session,
    store: &Store,
    cfg: &EngineConfig,
    caps: Caps,
    events: &UnboundedSender<Event>,
    name: &str,
) -> Result<(), SyncError> {
    let find = |store: &Store| -> Result<Option<franko_store::Folder>, SyncError> {
        Ok(folder::synced_folders(store, &cfg.account)?
            .into_iter()
            .find(|f| {
                f.info.name == name
                    || (franko_core::mailbox::is_inbox(name)
                        && franko_core::mailbox::is_inbox(&f.info.name))
            }))
    };
    let f = match find(store)? {
        Some(f) => f,
        None => {
            if folder::sync_list(s, store, &cfg.account, caps).await? {
                let _ = events.send(Event::FoldersChanged);
            }
            match find(store)? {
                Some(f) => f,
                None => return Ok(()),
            }
        }
    };
    sync_one(s, store, caps, events, &f).await?;
    prefetch(s, store, cfg).await?;
    Ok(())
}

async fn poll_folders(
    s: &mut Session,
    store: &Store,
    cfg: &EngineConfig,
    caps: Caps,
    events: &UnboundedSender<Event>,
    mode: PushMode,
) -> Result<(), SyncError> {
    if folder::sync_list(s, store, &cfg.account, caps).await? {
        let _ = events.send(Event::FoldersChanged);
    }
    for f in folder::synced_folders(store, &cfg.account)? {
        // Den Posteingang meldet IDLE.
        if mode == PushMode::Idle && franko_core::mailbox::is_inbox(&f.info.name) {
            continue;
        }
        sync_one(s, store, caps, events, &f).await?;
    }
    prefetch(s, store, cfg).await?;
    Ok(())
}

async fn prefetch(s: &mut Session, store: &Store, cfg: &EngineConfig) -> Result<(), SyncError> {
    if cfg.scope.prefetch_days == 0 {
        return Ok(());
    }
    let since = now() - i64::from(cfg.scope.prefetch_days) * 86_400;
    let folders = folder::synced_folders(store, &cfg.account)?;
    folder::prefetch(s, store, &folders, since).await?;
    Ok(())
}
