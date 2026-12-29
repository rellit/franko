//! Sync-Engine: ein Tokio-Task je Konto gleicht Server und Cache ab.
//!
//! - **Verbindungen:** eine Arbeitsverbindung für Abgleich und Aktionen, dazu – wenn erlaubt
//!   (`max_connections` ≥ 2) und der Server IDLE kann – eine Push-Verbindung. Mehr nie.
//! - **Ablauf:** verbinden, Warteschlange abspielen, Ordnerliste und alle abonnierten Ordner
//!   abgleichen, Inhalte jüngerer Mails vorab laden; danach auf Push, Befehle oder das
//!   Abfrageintervall warten.
//! - **Vorrang:** Den Inhalt einer Mail, die der Nutzer öffnet, holt die Engine zwischen zwei
//!   Ordnern bzw. zwei Paketen des Vorabladens; andere Befehle warten, bis der Abgleich fertig ist.
//! - **Fortschritt:** [`Event::Activity`] meldet, was gerade läuft (Statusleiste).
//! - **Fehler:** Netzfehler führen zu „offline“ und einem neuen Versuch mit wachsender Pause.
//!   Abgelehnte Anmeldung oder ein unbekanntes Zertifikat brauchen den Nutzer; die Engine wartet
//!   dann auf einen Befehl.
//! - **OAuth2 (M13):** Mit einer [`TokenSource`] holt die Engine vor jeder Anmeldung ein gültiges
//!   Zugangs-Token (erneuert bei Bedarf) und versucht es nach einer Ablehnung genau einmal mit
//!   einem frisch erneuerten. Ist keine Erneuerung möglich, meldet sie
//!   [`Attention::AuthRejected`] mit dem Grund – die Oberfläche bietet dann die Anmeldung im
//!   Browser an.
//!
//! Die Oberfläche bekommt [`Event`]s und liest selbst aus dem Cache.

mod folder;
mod push;
mod queue;
mod search;

use std::collections::{BTreeSet, VecDeque};
use std::sync::Arc;
use std::time::Duration;

use franko_core::account::{Account, AccountId, SyncScope};
use franko_core::credentials::{TokenError, TokenSource};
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
    /// Kein OAuth2-Zugangs-Token (M13).
    #[error(transparent)]
    Token(#[from] TokenError),
}

/// Alles, was die Engine für ein Konto braucht.
#[derive(Debug, Clone)]
pub struct EngineConfig {
    pub account: AccountId,
    pub imap: ImapConfig,
    /// Passwort, bei OAuth2 das zuletzt geholte Zugangs-Token.
    pub password: Secret,
    /// Bei OAuth2: liefert vor jeder Anmeldung ein gültiges Token ([`EngineConfig::with_tokens`]).
    pub tokens: Option<Arc<dyn TokenSource>>,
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
            tokens: None,
            store,
            scope: account.sync.clone(),
            retry: (Duration::from_secs(5), Duration::from_secs(300)),
            idle_restart: Duration::from_secs(25 * 60),
            keepalive: Duration::from_secs(10 * 60),
        }
    }
}

impl EngineConfig {
    /// OAuth2: Tokens kommen aus `tokens` statt aus dem Passwort.
    pub fn with_tokens(mut self, tokens: Arc<dyn TokenSource>) -> Self {
        self.tokens = Some(tokens);
        self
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
    /// Was die Engine gerade tut.
    Activity(Activity),
}

/// Was die Engine gerade tut (für die Statusleiste).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Activity {
    /// Nichts: wartet auf Push, Befehle oder das nächste Abfragen.
    Waiting,
    /// Änderungen aus der Warteschlange zum Server bringen.
    Queue,
    /// Einen Ordner abgleichen. `fetched` von etwa `expected` neuen Mails sind da
    /// (`expected` 0: nur Flags und Löschungen).
    Folder {
        folder: FolderId,
        fetched: usize,
        expected: usize,
    },
    /// Inhalte jüngerer Mails vorab laden: `done` von `total`.
    Prefetch {
        folder: FolderId,
        done: usize,
        total: usize,
    },
    /// Den Inhalt einer geöffneten Mail holen.
    Body(FolderId),
}

/// Befehle an die Engine.
#[derive(Debug)]
pub enum EngineCommand {
    /// Sofort alles abgleichen (oder sofort neu verbinden).
    SyncNow,
    /// Diesen Ordner sofort abgleichen, auch während eines laufenden Abgleichs; offline: sofort
    /// neu verbinden.
    SyncFolder(FolderId),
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
    /// LIST-STATUS (RFC 5819) mit HIGHESTMODSEQ: Die Ordnerliste zeigt schon, wo sich nichts
    /// geändert hat.
    pub list_status: bool,
    /// Gmail (`X-GM-EXT-1`): Ordner sind Labels, Abos sagen nichts aus.
    pub gmail: bool,
}

/// Was der Server kann und die Oberfläche anbieten darf.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Features {
    /// Sonderordner am Server markieren (METADATA, `/private/specialuse`).
    pub mark_special_use: bool,
    /// Gmail: Ordner sind Labels, Abonnieren und Abbestellen bewirken nichts.
    pub gmail: bool,
}

/// Verbindet, meldet an und schaltet ein, was der Server zusätzlich kann (QRESYNC, UTF-8,
/// Kompression).
pub(crate) async fn connect(
    cfg: &ImapConfig,
    password: &Secret,
) -> Result<(Session, Caps), ImapError> {
    let mut s = Session::connect(cfg).await?;
    s.login(&cfg.username, password, cfg.auth, cfg.plaintext_confirmed)
        .await?;
    s.identify().await?;
    let qresync = s.enable().await?;
    s.compress().await?;
    let c = s.capabilities();
    let condstore = c.has("CONDSTORE") || c.has("QRESYNC");
    let caps = Caps {
        condstore,
        qresync,
        idle: c.has("IDLE"),
        notify: c.has("NOTIFY"),
        list_extended: c.has("LIST-EXTENDED"),
        special_use: c.has("SPECIAL-USE"),
        metadata: c.has("METADATA"),
        move_: c.has("MOVE") || c.has("IMAP4rev2"),
        uidplus: c.has("UIDPLUS") || c.has("IMAP4rev2"),
        esearch: c.has("ESEARCH") || c.has("IMAP4rev2"),
        list_status: condstore && c.has("LIST-STATUS") && c.has("LIST-EXTENDED"),
        gmail: c.has("X-GM-EXT-1"),
    };
    Ok((s, caps))
}

/// Arbeitsverbindung aufbauen; bei OAuth2 vorher ein gültiges Token holen und nach einer
/// Ablehnung einmal mit einem erneuerten versuchen.
async fn login(cfg: &mut EngineConfig) -> Result<(Session, Caps), SyncError> {
    let Some(tokens) = cfg.tokens.clone() else {
        return Ok(connect(&cfg.imap, &cfg.password).await?);
    };
    cfg.password = tokens.access_token(false).await?;
    match connect(&cfg.imap, &cfg.password).await {
        Err(ImapError::AuthRejected(text)) => {
            tracing::info!(konto = %cfg.account, "Token abgelehnt, erneuere es");
            cfg.password = tokens.access_token(true).await?;
            connect(&cfg.imap, &cfg.password).await.map_err(|e| {
                tracing::debug!(%text, "auch das erneuerte Token wurde abgelehnt");
                e.into()
            })
        }
        other => Ok(other?),
    }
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
async fn wait(limit: Option<Duration>, pending: &mut Pending<'_>, cfg: &mut EngineConfig) -> Wait {
    let sleep = async {
        match limit {
            Some(d) => tokio::time::sleep(d).await,
            None => std::future::pending().await,
        }
    };
    tokio::pin!(sleep);
    loop {
        let cmd = match pending.deferred.pop_front() {
            Some(cmd) => Some(cmd),
            None => tokio::select! {
                () = &mut sleep => return Wait::Retry,
                cmd = pending.commands.recv() => cmd,
            },
        };
        match cmd {
            None | Some(EngineCommand::Shutdown) => return Wait::Shutdown,
            Some(EngineCommand::SetPassword(p)) => {
                cfg.password = p;
                return Wait::Retry;
            }
            Some(EngineCommand::SyncNow) => return Wait::Retry,
            Some(EngineCommand::SyncFolder(folder)) => {
                pending.asked.insert(folder);
                return Wait::Retry;
            }
            Some(EngineCommand::QueueChanged) => {}
            Some(EngineCommand::FetchBody(folder, uid)) => {
                pending.wanted.insert((folder, uid));
            }
            Some(EngineCommand::Search { reply, .. }) => {
                let _ = reply.send(Err("offline".into()));
            }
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
    // Inhalte, die die Oberfläche angefordert hat, und Befehle, die während eines Abgleichs kamen.
    let mut wanted = BTreeSet::new();
    let mut asked = BTreeSet::new();
    let mut deferred = VecDeque::new();
    loop {
        let _ = events.send(Event::Connecting);
        let mut pending = Pending {
            commands: &mut commands,
            deferred: &mut deferred,
            wanted: &mut wanted,
            asked: &mut asked,
        };
        let result = online(&mut cfg, &mut pending, &events, &mut delay).await;
        let limit = match result {
            Ok(()) => return,
            Err(SyncError::Imap(ImapError::AuthRejected(text))) => {
                tracing::warn!(konto = %cfg.account, "Anmeldung abgelehnt, warte auf den Nutzer");
                let _ = events.send(Event::NeedsAttention(Attention::AuthRejected(text)));
                None
            }
            Err(SyncError::Token(e)) if e.needs_user() => {
                tracing::warn!(konto = %cfg.account, "OAuth2-Freigabe ungültig, warte auf den Nutzer");
                let _ = events.send(Event::NeedsAttention(Attention::AuthRejected(
                    e.to_string(),
                )));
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
        let mut pending = Pending {
            commands: &mut commands,
            deferred: &mut deferred,
            wanted: &mut wanted,
            asked: &mut asked,
        };
        if let Wait::Shutdown = wait(limit, &mut pending, &mut cfg).await {
            return;
        }
    }
}

/// Befehle während einer Verbindung: angeforderte Inhalte (`wanted`) und Ordner (`asked`) gehen vor, alles andere
/// (`deferred`) wartet, bis ein laufender Abgleich fertig ist.
struct Pending<'a> {
    commands: &'a mut UnboundedReceiver<EngineCommand>,
    deferred: &'a mut VecDeque<EngineCommand>,
    wanted: &'a mut BTreeSet<(FolderId, u32)>,
    /// Ordner, die der Nutzer sofort abgeglichen haben will.
    asked: &'a mut BTreeSet<FolderId>,
}

impl Pending<'_> {
    /// Holt angekommene Befehle ab, ohne zu warten.
    fn collect(&mut self) {
        while let Ok(cmd) = self.commands.try_recv() {
            match cmd {
                EngineCommand::FetchBody(folder, uid) => {
                    self.wanted.insert((folder, uid));
                }
                EngineCommand::SyncFolder(folder) => {
                    self.asked.insert(folder);
                }
                other => self.deferred.push_back(other),
            }
        }
    }
}

/// Holt angeforderte Inhalte und Ordner sofort (zwischen zwei Schritten eines Abgleichs). `true`, wenn
/// dabei ein anderer Ordner geöffnet wurde.
async fn serve_wanted(
    s: &mut Session,
    store: &Store,
    cfg: &EngineConfig,
    caps: Caps,
    events: &UnboundedSender<Event>,
    pending: &mut Pending<'_>,
) -> Result<bool, SyncError> {
    pending.collect();
    let mut opened = false;
    loop {
        if let Some((folder, uid)) = pending.wanted.first().copied() {
            opened |= fetch_wanted(s, store, cfg, events, folder, uid).await?;
            pending.wanted.remove(&(folder, uid));
        } else if let Some(id) = pending.asked.pop_first() {
            if let Some(f) = folder::any_folder(store, &cfg.account, id)? {
                sync_one(s, store, caps, events, &f).await?;
                opened = true;
            }
        } else {
            return Ok(opened);
        }
        pending.collect();
    }
}

/// Worauf die Arbeitsverbindung gewartet hat.
enum Wake {
    Command(Option<EngineCommand>),
    Push(Option<Trigger>),
    Timer,
}

/// Eine Verbindungsphase. `Ok(())` heißt: beenden.
async fn online(
    cfg: &mut EngineConfig,
    pending: &mut Pending<'_>,
    events: &UnboundedSender<Event>,
    delay: &mut Duration,
) -> Result<(), SyncError> {
    let store = cfg.store.clone();
    let (mut work, caps) = login(cfg).await?;
    tracing::info!(
        konto = %cfg.account,
        qresync = caps.qresync,
        condstore = caps.condstore,
        idle = caps.idle,
        notify = caps.notify,
        gepackt = work.is_compressed(),
        utf8 = work.is_utf8(),
        "verbunden"
    );

    // Erst die Warteschlange, dann der Abgleich: sonst überschriebe der Server-Stand die
    // Änderungen, die der Nutzer offline gemacht hat.
    let _ = events.send(Event::Features(Features {
        mark_special_use: caps.metadata,
        gmail: caps.gmail,
    }));
    let replayed = replay(&mut work, &store, cfg, caps, events).await?;
    if replayed.folders && folder::sync_list(&mut work, &store, &cfg.account, caps).await? {
        let _ = events.send(Event::FoldersChanged);
    }
    // Wer gerade auf eine Mail wartet, bekommt sie vor dem Abgleich.
    serve_wanted(&mut work, &store, cfg, caps, events, pending).await?;
    full_sync(&mut work, &store, cfg, caps, events, pending).await?;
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
    prefetch(&mut work, &store, cfg, caps, events, pending).await?;
    let _ = events.send(Event::Idle);

    let poll = Duration::from_secs(u64::from(cfg.scope.poll_interval_secs.max(1)));
    let mut last_poll = Instant::now();
    let mut last_command = Instant::now();
    loop {
        serve_wanted(&mut work, &store, cfg, caps, events, pending).await?;
        let wake = match pending.deferred.pop_front() {
            Some(cmd) => Wake::Command(Some(cmd)),
            None => {
                let _ = events.send(Event::Activity(Activity::Waiting));
                let next_poll = last_poll + poll;
                let next_keepalive = last_command + cfg.keepalive;
                let at = if mode == PushMode::Notify {
                    next_keepalive
                } else {
                    next_poll.min(next_keepalive)
                };
                tokio::select! {
                    cmd = pending.commands.recv() => Wake::Command(cmd),
                    trigger = push_rx.recv(), if push.is_some() => Wake::Push(trigger),
                    () = tokio::time::sleep_until(at) => Wake::Timer,
                }
            }
        };
        last_command = Instant::now();
        match wake {
            Wake::Command(None | Some(EngineCommand::Shutdown)) => {
                drop(push);
                work.logout().await;
                return Ok(());
            }
            Wake::Command(Some(EngineCommand::SyncNow)) => {
                full_sync(&mut work, &store, cfg, caps, events, pending).await?;
                prefetch(&mut work, &store, cfg, caps, events, pending).await?;
                last_poll = Instant::now();
                let _ = events.send(Event::Idle);
            }
            Wake::Command(Some(EngineCommand::QueueChanged)) => {
                let replayed = replay(&mut work, &store, cfg, caps, events).await?;
                after_replay(&mut work, &store, cfg, caps, events, pending, replayed).await?;
            }
            Wake::Command(Some(EngineCommand::SetPassword(p))) => cfg.password = p,
            Wake::Command(Some(EngineCommand::FetchBody(folder, uid))) => {
                pending.wanted.insert((folder, uid));
            }
            // Erledigt `serve_wanted` am Anfang der Schleife.
            Wake::Command(Some(EngineCommand::SyncFolder(folder))) => {
                pending.asked.insert(folder);
            }
            Wake::Command(Some(EngineCommand::Search {
                folder,
                criteria,
                reply,
            })) => match search::search(&mut work, &folder, &criteria, caps).await {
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
            },
            Wake::Push(trigger) => {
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
                            if inbox_differs(&store, &cfg.account, &info)?
                                && !folders.iter().any(|f| franko_core::mailbox::is_inbox(f))
                            {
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
                    sync_named(&mut work, &store, cfg, caps, events, pending, &name).await?;
                }
            }
            Wake::Timer => {
                if mode != PushMode::Notify && Instant::now() >= last_poll + poll {
                    last_poll = Instant::now();
                    poll_folders(&mut work, &store, cfg, caps, events, pending, mode).await?;
                } else {
                    work.run_ok(Command::new("NOOP")).await?;
                }
            }
        }
    }
}

/// Spielt die Warteschlange ab (und meldet das, wenn etwas zu tun ist).
async fn replay(
    s: &mut Session,
    store: &Store,
    cfg: &EngineConfig,
    caps: Caps,
    events: &UnboundedSender<Event>,
) -> Result<queue::Replayed, SyncError> {
    if !store.queued(&cfg.account)?.is_empty() {
        let _ = events.send(Event::Activity(Activity::Queue));
    }
    queue::replay(s, store, &cfg.account, caps).await
}

/// Holt einen angeforderten Inhalt und meldet das Ergebnis. `true`, wenn dafür ein Ordner
/// geöffnet wurde.
async fn fetch_wanted(
    s: &mut Session,
    store: &Store,
    cfg: &EngineConfig,
    events: &UnboundedSender<Event>,
    folder: FolderId,
    uid: u32,
) -> Result<bool, SyncError> {
    if store.body(folder, uid)?.is_some() {
        let _ = events.send(Event::BodyLoaded(folder, uid));
        return Ok(false);
    }
    let Some(f) = folder::any_folder(store, &cfg.account, folder)? else {
        let _ = events.send(Event::BodyMissing(folder, uid));
        return Ok(false);
    };
    let _ = events.send(Event::Activity(Activity::Body(folder)));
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
    Ok(true)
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
    pending: &mut Pending<'_>,
) -> Result<(), SyncError> {
    let (changed, stand) = folder::sync_list_status(s, store, &cfg.account, caps).await?;
    if changed {
        let _ = events.send(Event::FoldersChanged);
    }
    for f in folder::synced_folders(store, &cfg.account)? {
        serve_wanted(s, store, cfg, caps, events, pending).await?;
        sync_listed(s, store, caps, events, &f, &stand).await?;
    }
    Ok(())
}

/// Wie [`sync_one`], öffnet den Ordner aber nur, wenn sein Stand aus der Ordnerliste vom Cache
/// abweicht.
async fn sync_listed(
    s: &mut Session,
    store: &Store,
    caps: Caps,
    events: &UnboundedSender<Event>,
    f: &franko_store::Folder,
    stand: &folder::Stand,
) -> Result<(), SyncError> {
    // Über den gerade geöffneten Ordner muss STATUS nichts Aktuelles sagen (RFC 3501, 6.3.10).
    if s.selected() != Some(f.info.name.as_str())
        && let Some(info) = stand.get(&f.info.name)
        && folder::unchanged(store, f, info)?
    {
        store.set_folder_state(f.id, store.folder_state(f.id)?, now())?;
        let _ = events.send(Event::FolderSynced(f.id));
        return Ok(());
    }
    sync_one(s, store, caps, events, f).await
}

async fn sync_one(
    s: &mut Session,
    store: &Store,
    caps: Caps,
    events: &UnboundedSender<Event>,
    f: &franko_store::Folder,
) -> Result<(), SyncError> {
    let folder = f.id;
    let progress = |fetched, expected| {
        let _ = events.send(Event::Activity(Activity::Folder {
            folder,
            fetched,
            expected,
        }));
    };
    progress(0, 0);
    let mut report = progress;
    match folder::sync_folder(s, store, f, caps, now(), &mut report).await {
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
    pending: &mut Pending<'_>,
    replayed: queue::Replayed,
) -> Result<(), SyncError> {
    if replayed.folders && folder::sync_list(s, store, &cfg.account, caps).await? {
        let _ = events.send(Event::FoldersChanged);
    }
    for name in &replayed.touched {
        sync_named(s, store, cfg, caps, events, pending, name).await?;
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
    pending: &mut Pending<'_>,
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
    prefetch(s, store, cfg, caps, events, pending).await?;
    Ok(())
}

async fn poll_folders(
    s: &mut Session,
    store: &Store,
    cfg: &EngineConfig,
    caps: Caps,
    events: &UnboundedSender<Event>,
    pending: &mut Pending<'_>,
    mode: PushMode,
) -> Result<(), SyncError> {
    let (changed, stand) = folder::sync_list_status(s, store, &cfg.account, caps).await?;
    if changed {
        let _ = events.send(Event::FoldersChanged);
    }
    for f in folder::synced_folders(store, &cfg.account)? {
        // Den Posteingang meldet IDLE.
        if mode == PushMode::Idle && franko_core::mailbox::is_inbox(&f.info.name) {
            continue;
        }
        serve_wanted(s, store, cfg, caps, events, pending).await?;
        sync_listed(s, store, caps, events, &f, &stand).await?;
    }
    prefetch(s, store, cfg, caps, events, pending).await?;
    Ok(())
}

/// Lädt Inhalte jüngerer Mails vorab, paketweise; zwischen zwei Paketen kommen angeforderte
/// Inhalte dran.
async fn prefetch(
    s: &mut Session,
    store: &Store,
    cfg: &EngineConfig,
    caps: Caps,
    events: &UnboundedSender<Event>,
    pending: &mut Pending<'_>,
) -> Result<(), SyncError> {
    if cfg.scope.prefetch_days == 0 {
        return Ok(());
    }
    let since = now() - i64::from(cfg.scope.prefetch_days) * 86_400;
    for f in folder::synced_folders(store, &cfg.account)? {
        let mut uids = folder::prefetch_uids(store, &f, since)?;
        let total = uids.len();
        let mut done = 0;
        let mut examine = true;
        for chunk in uids.chunks_mut(folder::BODY_BATCH) {
            if serve_wanted(s, store, cfg, caps, events, pending).await? {
                examine = true;
            }
            let _ = events.send(Event::Activity(Activity::Prefetch {
                folder: f.id,
                done,
                total,
            }));
            folder::fetch_bodies(s, store, &f, chunk, examine).await?;
            examine = false;
            done += chunk.len();
        }
    }
    Ok(())
}
