//! Abgleich der Ordnerliste und einzelner Ordner, Vorabladen von Inhalten.

use std::collections::{HashMap, HashSet};

use franko_core::account::AccountId;
use franko_store::{FlagUpdate, Folder, FolderId, FolderInfo, FolderState, MessageHeader, Store};

use super::{Caps, SyncError};
use crate::command::Command;
use crate::proto::{self, SelectInfo, StatusInfo, uid_set};
use crate::response::Status;
use crate::session::Session;

/// So viele Kopfdaten schreibt der Abgleich je Transaktion.
const BATCH: usize = 500;
/// So viele Inhalte holt ein FETCH beim Vorabladen.
pub(crate) const BODY_BATCH: usize = 20;
/// Größere Mails (meist mit Anhängen) lädt Franko erst bei Bedarf.
pub const PREFETCH_MAX_SIZE: u32 = 1024 * 1024;

/// Holt die Ordnerliste und übernimmt sie in den Cache. Liefert, ob sich etwas geändert hat.
pub(crate) async fn sync_list(
    s: &mut Session,
    store: &Store,
    account: &AccountId,
    caps: Caps,
) -> Result<bool, SyncError> {
    let entries = list(s, caps, None).await?;
    Ok(store.sync_folder_list(account, &entries)?)
}

/// Stand der Ordner laut `LIST … RETURN (STATUS …)`; leer, wenn der Server das nicht kann.
pub(crate) type Stand = HashMap<String, StatusInfo>;

/// Wie [`sync_list`], fragt aber in derselben Runde auch den Stand jedes Ordners ab.
pub(crate) async fn sync_list_status(
    s: &mut Session,
    store: &Store,
    account: &AccountId,
    caps: Caps,
) -> Result<(bool, Stand), SyncError> {
    let mut stand = Stand::new();
    let entries = if caps.list_status {
        match list(s, caps, Some(&mut stand)).await {
            // Manche Server bieten es an und lehnen es doch ab.
            Err(SyncError::Imap(crate::ImapError::Command { .. })) => {
                stand.clear();
                list(s, caps, None).await?
            }
            other => other?,
        }
    } else {
        list(s, caps, None).await?
    };
    Ok((store.sync_folder_list(account, &entries)?, stand))
}

/// Zeigt der Stand aus der Ordnerliste, dass der Cache nichts verpasst hat? HIGHESTMODSEQ steigt
/// mit jeder Flag-Änderung, UIDNEXT mit jeder neuen Mail; Löschungen zeigt die Anzahl.
pub(crate) fn unchanged(
    store: &Store,
    folder: &Folder,
    info: &StatusInfo,
) -> Result<bool, SyncError> {
    let state = store.folder_state(folder.id)?;
    Ok(state.uidvalidity.is_some()
        && info.uidvalidity == state.uidvalidity
        && info.uidnext.is_some()
        && info.uidnext == state.uidnext
        && info.highestmodseq.is_some_and(|m| m > 0)
        && info.highestmodseq == state.highestmodseq
        && info.messages == Some(folder.total))
}

/// Fragt die Ordnerliste ab, mit `stand` auch die Zahlen dazu.
async fn list(
    s: &mut Session,
    caps: Caps,
    mut stand: Option<&mut Stand>,
) -> Result<Vec<FolderInfo>, SyncError> {
    let mut entries: Vec<FolderInfo> = Vec::new();
    let with_status = stand.is_some();
    let mut take = |r: crate::Response| {
        if let Some(stand) = &mut stand
            && let Some((name, info)) = proto::status(&r)
        {
            stand.insert(name, info);
            return;
        }
        if let Some(f) = proto::list_entry(&r)
            && !entries.iter().any(|e| e.name == f.name)
        {
            entries.push(f);
        }
    };
    if caps.list_extended {
        let mut ret = vec!["SUBSCRIBED"];
        if caps.special_use {
            ret.push("SPECIAL-USE");
        }
        if with_status {
            ret.push("STATUS (MESSAGES UIDNEXT UIDVALIDITY HIGHESTMODSEQ)");
        }
        let cmd = Command::new("LIST")
            .astring("")
            .raw("\"*\"")
            .raw(&format!("RETURN ({})", ret.join(" ")));
        s.run_each_ok(cmd, &mut take).await?;
    } else {
        s.run_each_ok(Command::new("LIST").astring("").raw("\"*\""), &mut take)
            .await?;
        let mut subscribed = HashSet::new();
        s.run_each_ok(Command::new("LSUB").astring("").raw("\"*\""), |r| {
            if let Some(f) = proto::list_entry(&r) {
                subscribed.insert(f.name);
            }
        })
        .await?;
        for e in &mut entries {
            e.subscribed = subscribed.contains(&e.name);
        }
    }
    for e in &mut entries {
        // Den Posteingang zeigt und gleicht Franko immer ab, auch ohne Abo. Gmail meldet Labels
        // meist als nicht abonniert; was dort sichtbar ist, regelt „In IMAP anzeigen“.
        if caps.gmail || franko_core::mailbox::is_inbox(&e.name) {
            e.subscribed = true;
        }
    }
    Ok(entries)
}

/// Ordner, die Franko von selbst abgleicht ([`FolderInfo::auto_sync`]), Posteingang zuerst.
pub(crate) fn synced_folders(store: &Store, account: &AccountId) -> Result<Vec<Folder>, SyncError> {
    Ok(store
        .folders(account)?
        .into_iter()
        .filter(|f| f.info.auto_sync())
        .collect())
}

/// Ein auswählbarer Ordner des Kontos, auch wenn Franko ihn nicht von selbst abgleicht.
pub(crate) fn any_folder(
    store: &Store,
    account: &AccountId,
    id: FolderId,
) -> Result<Option<Folder>, SyncError> {
    Ok(store
        .folders(account)?
        .into_iter()
        .find(|f| f.id == id && f.info.selectable))
}

/// Was ein Ordnerabgleich verändert hat.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Report {
    pub new: usize,
    pub changed: usize,
    pub removed: usize,
    pub reset: bool,
}

/// Gleicht einen Ordner ab: UIDVALIDITY prüfen, Änderungen und Löschungen übernehmen, neue Mails
/// holen. Mit QRESYNC kommt alles in der Antwort auf EXAMINE, mit CONDSTORE nur die seit dem
/// letzten Mal geänderten Flags, sonst vergleicht Franko alle UIDs und Flags.
///
/// `progress(geholt, erwartet)` meldet neue Kopfdaten, während sie ankommen.
pub(crate) async fn sync_folder(
    s: &mut Session,
    store: &Store,
    folder: &Folder,
    caps: Caps,
    now: i64,
    progress: &mut (dyn FnMut(usize, usize) + Send),
) -> Result<Report, SyncError> {
    let id = folder.id;
    let mut state = store.folder_state(id)?;
    let mut known_max = store.max_uid(id)?;
    let known_modseq = state.highestmodseq.filter(|m| *m > 0);
    let qresync = caps.qresync && state.uidvalidity.is_some() && known_modseq.is_some();

    let mut cmd = Command::new("EXAMINE").mailbox(&folder.info.name);
    if qresync {
        let mut arg = format!(
            "(QRESYNC ({} {}",
            state.uidvalidity.unwrap_or_default(),
            known_modseq.unwrap_or_default()
        );
        if let Some(max) = known_max {
            arg.push_str(&format!(" 1:{max}"));
        }
        arg.push_str("))");
        cmd = cmd.raw(&arg);
    } else if caps.condstore {
        cmd = cmd.raw("(CONDSTORE)");
    }
    let mut info = SelectInfo::default();
    let mut vanished: Vec<std::ops::RangeInclusive<u32>> = Vec::new();
    let mut flag_updates: Vec<FlagUpdate> = Vec::new();
    let status = s
        .run_each(cmd, |r| {
            if info.note(&r) {
                return;
            }
            if let Some(v) = proto::vanished(&r) {
                vanished.extend(v);
            } else if let Some(f) = proto::fetch(&r)
                && let (Some(uid), Some(flags)) = (f.uid, f.flags)
            {
                flag_updates.push(FlagUpdate {
                    uid,
                    flags,
                    modseq: f.modseq.unwrap_or(0),
                });
            }
        })
        .await?;
    if status.status != Status::Ok {
        return Err(SyncError::Imap(crate::ImapError::Command {
            command: "EXAMINE".into(),
            text: status.text,
        }));
    }
    let mut report = Report::default();

    // UIDVALIDITY gewechselt: alle UIDs sind ungültig, der Ordner wird neu aufgebaut.
    if let (Some(old), Some(new)) = (state.uidvalidity, info.uidvalidity)
        && old != new
    {
        tracing::info!(
            ordner = id.0,
            "UIDVALIDITY gewechselt, Ordner wird neu aufgebaut"
        );
        store.reset_folder(id, new)?;
        state = FolderState {
            uidvalidity: Some(new),
            ..FolderState::default()
        };
        known_max = None;
        report.reset = true;
    }

    // 1. Bekannte Mails: Flags und Löschungen.
    if let Some(max) = known_max {
        if qresync && !report.reset {
            let local: HashSet<u32> = store.uids(id)?.into_iter().collect();
            let gone: Vec<u32> = vanished
                .iter()
                .flat_map(|r| {
                    // Nur bekannte UIDs: VANISHED darf großzügige Bereiche melden.
                    let (a, b) = (*r.start(), (*r.end()).min(max));
                    (a..=b).filter(|u| local.contains(u)).collect::<Vec<_>>()
                })
                .collect();
            report.removed += store.remove_uids(id, &gone)?;
            report.changed += store.update_flags(id, &flag_updates)?;
        } else if caps.condstore && !info.nomodseq && known_modseq.is_some() {
            let mut updates = Vec::new();
            let cmd = Command::new("UID FETCH").raw(&format!(
                "1:{max} (UID FLAGS) (CHANGEDSINCE {})",
                known_modseq.unwrap_or_default()
            ));
            s.run_each_ok(cmd, |r| {
                if let Some(f) = proto::fetch(&r)
                    && let (Some(uid), Some(flags)) = (f.uid, f.flags)
                {
                    updates.push(FlagUpdate {
                        uid,
                        flags,
                        modseq: f.modseq.unwrap_or(0),
                    });
                }
            })
            .await?;
            report.changed += store.update_flags(id, &updates)?;
            report.removed += remove_missing(s, store, folder, max).await?;
        } else {
            let (changed, removed) = compare_all(s, store, folder, max).await?;
            report.changed += changed;
            report.removed += removed;
        }
    }

    // 2. Neue Mails: ab dem UIDNEXT des letzten Abgleichs. Die höchste UID im Cache reicht nicht,
    // denn verschobene Mails ziehen mit ihrer neuen UID (COPYUID) schon vorher ein – Mails mit
    // kleineren neuen UIDs (z. B. eine Kopie) fehlten sonst.
    let after_cache = known_max.map_or(1, |m| m + 1);
    let start = state
        .uidnext
        .filter(|_| state.uidvalidity.is_some() && state.uidvalidity == info.uidvalidity)
        .map_or(after_cache, |next| next.min(after_cache));
    let maybe_new = info.exists > 0 && info.uidnext.is_none_or(|next| start < next);
    if maybe_new {
        // Grob: was der Server mehr hat als der Cache (nach neuem UIDVALIDITY alles).
        let local = if report.reset { 0 } else { folder.total };
        let expected = info.exists.saturating_sub(local) as usize;
        progress(0, expected);
        let mut on_batch = |n: usize| progress(n, expected.max(n));
        report.new += fetch_headers(s, store, folder, start, caps.condstore, &mut on_batch).await?;
    }

    // 3. Stand merken.
    let highestmodseq = if caps.condstore && !info.nomodseq {
        info.highestmodseq
    } else {
        None
    };
    let uidnext = info
        .uidnext
        .or_else(|| store.max_uid(id).ok().flatten().map(|m| m + 1));
    store.set_folder_state(
        id,
        FolderState {
            uidvalidity: info.uidvalidity.or(state.uidvalidity),
            uidnext,
            highestmodseq,
        },
        now,
    )?;
    tracing::debug!(
        ordner = id.0,
        neu = report.new,
        geaendert = report.changed,
        entfernt = report.removed,
        "Ordner abgeglichen"
    );
    Ok(report)
}

/// Holt Kopfdaten ab `start` und schreibt sie in Paketen.
async fn fetch_headers(
    s: &mut Session,
    store: &Store,
    folder: &Folder,
    start: u32,
    condstore: bool,
    progress: &mut (dyn FnMut(usize) + Send),
) -> Result<usize, SyncError> {
    let items = if condstore {
        "(UID FLAGS INTERNALDATE RFC822.SIZE ENVELOPE BODYSTRUCTURE MODSEQ \
         BODY.PEEK[HEADER.FIELDS (REFERENCES)])"
    } else {
        "(UID FLAGS INTERNALDATE RFC822.SIZE ENVELOPE BODYSTRUCTURE \
         BODY.PEEK[HEADER.FIELDS (REFERENCES)])"
    };
    let mut batch: Vec<MessageHeader> = Vec::with_capacity(BATCH);
    let mut written = 0;
    let mut store_error = None;
    let cmd = Command::new("UID FETCH").raw(&format!("{start}:* {items}"));
    s.run_each_ok(cmd, |r| {
        let Some(h) = proto::fetch(&r).and_then(proto::Fetched::into_header) else {
            return;
        };
        // `n:*` liefert auch die höchste vorhandene Mail, wenn es keine neuere gibt.
        if h.uid < start {
            return;
        }
        batch.push(h);
        if batch.len() >= BATCH && store_error.is_none() {
            match store.upsert_headers(folder.id, &batch) {
                Ok(()) => {
                    written += batch.len();
                    progress(written);
                }
                Err(e) => store_error = Some(e),
            }
            batch.clear();
        }
    })
    .await?;
    if let Some(e) = store_error {
        return Err(e.into());
    }
    store.upsert_headers(folder.id, &batch)?;
    written += batch.len();
    progress(written);
    Ok(written)
}

/// Entfernt Mails, die der Server nicht mehr kennt (UID SEARCH).
async fn remove_missing(
    s: &mut Session,
    store: &Store,
    folder: &Folder,
    max: u32,
) -> Result<usize, SyncError> {
    let mut server: HashSet<u32> = HashSet::new();
    s.run_each_ok(
        Command::new("UID SEARCH").raw(&format!("UID 1:{max}")),
        |r| {
            if let Some(ids) = proto::search(&r) {
                server.extend(ids);
            }
        },
    )
    .await?;
    let gone: Vec<u32> = store
        .uids(folder.id)?
        .into_iter()
        .filter(|u| !server.contains(u))
        .collect();
    Ok(store.remove_uids(folder.id, &gone)?)
}

/// Abgleich ohne CONDSTORE: alle Flags holen und vergleichen.
async fn compare_all(
    s: &mut Session,
    store: &Store,
    folder: &Folder,
    max: u32,
) -> Result<(usize, usize), SyncError> {
    let local: HashMap<u32, String> = store.uid_flags(folder.id)?.into_iter().collect();
    let mut seen: HashSet<u32> = HashSet::with_capacity(local.len());
    let mut updates = Vec::new();
    s.run_each_ok(
        Command::new("UID FETCH").raw(&format!("1:{max} (UID FLAGS)")),
        |r| {
            if let Some(f) = proto::fetch(&r)
                && let (Some(uid), Some(flags)) = (f.uid, f.flags)
            {
                seen.insert(uid);
                if local.get(&uid).is_some_and(|old| *old != flags.join(" ")) {
                    updates.push(FlagUpdate {
                        uid,
                        flags,
                        modseq: 0,
                    });
                }
            }
        },
    )
    .await?;
    let changed = store.update_flags(folder.id, &updates)?;
    let gone: Vec<u32> = local
        .keys()
        .filter(|u| !seen.contains(u))
        .copied()
        .collect();
    let mut gone = gone;
    gone.sort_unstable();
    let removed = store.remove_uids(folder.id, &gone)?;
    Ok((changed, removed))
}

/// Mails ab `since` ohne Inhalt im Cache, die vorab geladen werden (bis
/// [`PREFETCH_MAX_SIZE`]).
pub(crate) fn prefetch_uids(
    store: &Store,
    folder: &Folder,
    since: i64,
) -> Result<Vec<u32>, SyncError> {
    Ok(store.uids_without_body(folder.id, since, PREFETCH_MAX_SIZE)?)
}

/// Lädt die Inhalte eines Pakets (höchstens [`BODY_BATCH`] UIDs). `examine`: den Ordner vorher
/// öffnen (beim ersten Paket und wenn dazwischen ein anderer Ordner offen war).
pub(crate) async fn fetch_bodies(
    s: &mut Session,
    store: &Store,
    folder: &Folder,
    uids: &mut [u32],
    examine: bool,
) -> Result<usize, SyncError> {
    if uids.is_empty() {
        return Ok(0);
    }
    if examine {
        s.run_ok(Command::new("EXAMINE").mailbox(&folder.info.name))
            .await?;
    }
    uids.sort_unstable();
    let mut total = 0;
    let mut store_error = None;
    let cmd = Command::new("UID FETCH").raw(&format!("{} (UID BODY.PEEK[])", uid_set(uids)));
    s.run_each_ok(cmd, |r| {
        if let Some(f) = proto::fetch(&r)
            && let (Some(uid), Some(body)) = (f.uid, f.body)
            && store_error.is_none()
        {
            match store.set_body(folder.id, uid, &body) {
                Ok(()) => total += 1,
                Err(e) => store_error = Some(e),
            }
        }
    })
    .await?;
    if let Some(e) = store_error {
        return Err(e.into());
    }
    Ok(total)
}

/// Holt den Inhalt einer Mail sofort (beim Öffnen einer Mail, deren Inhalt noch nicht im Cache
/// liegt). `false`, wenn es die Mail am Server nicht mehr gibt.
pub(crate) async fn fetch_body(
    s: &mut Session,
    store: &Store,
    folder: &Folder,
    uid: u32,
) -> Result<bool, SyncError> {
    s.run_ok(Command::new("EXAMINE").mailbox(&folder.info.name))
        .await?;
    let mut found = false;
    let mut store_error = None;
    let cmd = Command::new("UID FETCH").raw(&format!("{uid} (UID BODY.PEEK[])"));
    s.run_each_ok(cmd, |r| {
        if let Some(f) = proto::fetch(&r)
            && let (Some(u), Some(body)) = (f.uid, f.body)
            && u == uid
            && store_error.is_none()
        {
            match store.set_body(folder.id, uid, &body) {
                Ok(()) => found = true,
                Err(e) => store_error = Some(e),
            }
        }
    })
    .await?;
    if let Some(e) = store_error {
        return Err(e.into());
    }
    Ok(found)
}
