//! Lokaler Cache: SQLite (gebündelt) für Ordner, Kopfdaten, Flags und die Offline-Warteschlange,
//! Mail-Inhalte als Dateien daneben. Die Oberfläche liest nur von hier; schreiben tut die
//! Sync-Engine. Der Cache lässt sich jederzeit löschen und wird vom Server neu aufgebaut.
//!
//! Aufrufe sind blockierend (lokale Datei, Millisekunden). Die Oberfläche ruft sie über
//! Hintergrund-Tasks auf, die Sync-Engine in kleinen Transaktionen.

mod blob;
mod model;
mod moves;
mod outbox;
mod schema;
pub mod search;
mod threads;

use std::path::Path;
use std::sync::{Mutex, MutexGuard, PoisonError};

use franko_core::account::AccountId;
use franko_core::action::Action;
use rusqlite::{Connection, OptionalExtension, Transaction, params};

pub use model::*;
pub use moves::Moved;
pub use outbox::{DraftFile, INTERRUPTED, KnownAddress, NewOutgoing, OutboxItem, OutboxSummary};

use blob::Blobs;
use franko_core::i18n::{tr, trf};
use model::has_flag;

/// Fehler des Caches. Enthält nie Mail-Inhalte.
#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("{}", trf("Cache-Datenbank: {error}", &[("error", .0)]))]
    Sql(#[from] rusqlite::Error),
    #[error("{}", trf("Cache-Dateien: {error}", &[("error", .0)]))]
    Io(#[from] std::io::Error),
    #[error("{}", trf(
        "Der Cache stammt von einer neueren Franko-Version (Schema {found}, unterstützt {supported})",
        &[("found", .found), ("supported", .supported)]
    ))]
    TooNew { found: i64, supported: i64 },
    #[error("{}", tr("Eintrag der Warteschlange unlesbar"))]
    BadAction,
}

pub type Result<T> = std::result::Result<T, StoreError>;

/// Der Cache.
#[derive(Debug)]
pub struct Store {
    conn: Mutex<Connection>,
    blobs: Blobs,
}

impl Store {
    /// Öffnet (oder erzeugt) den Cache in `dir`: `cache.sqlite` und `blobs/`.
    pub fn open(dir: &Path) -> Result<Self> {
        Self::open_split(dir, &dir.join("blobs"))
    }

    /// Datenbank (mit Offline-Warteschlange) in `db_dir`, Inhalte in `blob_dir`. Inhalte dürfen
    /// verschwinden (Cache-Verzeichnis geleert): sie werden dann neu geladen.
    pub fn open_split(db_dir: &Path, blob_dir: &Path) -> Result<Self> {
        std::fs::create_dir_all(db_dir)?;
        let conn = Connection::open(db_dir.join("cache.sqlite"))?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        Self::init(conn, Blobs::Dir(blob_dir.to_path_buf()))
    }

    /// Cache nur im Arbeitsspeicher (Tests, Messungen).
    pub fn open_in_memory() -> Result<Self> {
        Self::init(
            Connection::open_in_memory()?,
            Blobs::Memory(Mutex::default()),
        )
    }

    fn init(mut conn: Connection, blobs: Blobs) -> Result<Self> {
        conn.pragma_update(None, "foreign_keys", "ON")?;
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        schema::migrate(&mut conn)?;
        backfill_texts(&mut conn)?;
        Ok(Self {
            conn: Mutex::new(conn),
            blobs,
        })
    }

    fn conn(&self) -> MutexGuard<'_, Connection> {
        // Ein Panic in einem anderen Thread lässt SQLite in einem gültigen Zustand zurück.
        self.conn.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn tx<T>(&self, f: impl FnOnce(&Transaction<'_>) -> Result<T>) -> Result<T> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        let out = f(&tx)?;
        tx.commit()?;
        Ok(out)
    }

    // --------------------------------------------------------------------------------------------
    // Ordner

    /// Übernimmt die Ordnerliste eines Kontos: neue anlegen, vorhandene aktualisieren, verschwundene
    /// samt Mails entfernen. Liefert, ob sich etwas geändert hat.
    pub fn sync_folder_list(&self, account: &AccountId, list: &[FolderInfo]) -> Result<bool> {
        let removed_bodies = self.tx(|tx| {
            let mut changed = false;
            let existing: Vec<(i64, String)> = {
                let mut q = tx.prepare("SELECT id, name FROM folders WHERE account = ?1")?;
                q.query_map([account.as_str()], |r| Ok((r.get(0)?, r.get(1)?)))?
                    .collect::<rusqlite::Result<_>>()?
            };
            let mut bodies = Vec::new();
            for (id, name) in &existing {
                if !list.iter().any(|f| &f.name == name) {
                    bodies.extend(bodies_of(tx, "folder = ?1", [id])?);
                    tx.execute("DELETE FROM folders WHERE id = ?1", [id])?;
                    changed = true;
                }
            }
            for f in list {
                let attributes = f.attributes.join(" ");
                let delimiter = f.delimiter.map(String::from);
                let n = tx.execute(
                    "INSERT INTO folders (account, name, delimiter, attributes, special_use, \
                     subscribed, selectable) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7) \
                     ON CONFLICT(account, name) DO UPDATE SET delimiter = ?3, attributes = ?4, \
                     special_use = ?5, subscribed = ?6, selectable = ?7 \
                     WHERE delimiter IS NOT ?3 OR attributes IS NOT ?4 OR special_use IS NOT ?5 \
                     OR subscribed IS NOT ?6 OR selectable IS NOT ?7",
                    params![
                        account.as_str(),
                        f.name,
                        delimiter,
                        attributes,
                        f.special_use,
                        f.subscribed,
                        f.selectable
                    ],
                )?;
                changed |= n > 0;
            }
            Ok((changed, bodies))
        })?;
        let (changed, bodies) = removed_bodies;
        self.collect_garbage(&bodies)?;
        Ok(changed)
    }

    /// Alle Ordner eines Kontos, nach Name sortiert (der Posteingang zuerst).
    pub fn folders(&self, account: &AccountId) -> Result<Vec<Folder>> {
        let conn = self.conn();
        let mut q = conn.prepare_cached(
            "SELECT f.id, f.name, f.delimiter, f.attributes, f.special_use, f.subscribed, \
             f.selectable, f.uidvalidity, f.uidnext, f.highestmodseq, f.synced_at, \
             (SELECT COUNT(*) FROM messages m WHERE m.deleted = 0 \
              AND ((m.folder = f.id AND m.moving_to IS NULL) OR m.moving_to = f.id)), \
             (SELECT COUNT(*) FROM messages m WHERE m.seen = 0 AND m.deleted = 0 \
              AND ((m.folder = f.id AND m.moving_to IS NULL) OR m.moving_to = f.id)) \
             FROM folders f WHERE f.account = ?1 \
             ORDER BY UPPER(f.name) <> 'INBOX', f.name",
        )?;
        let rows = q.query_map([account.as_str()], |r| {
            let attributes: String = r.get(3)?;
            let delimiter: Option<String> = r.get(2)?;
            Ok(Folder {
                id: FolderId(r.get(0)?),
                info: FolderInfo {
                    name: r.get(1)?,
                    delimiter: delimiter.and_then(|d| d.chars().next()),
                    attributes: attributes.split_whitespace().map(String::from).collect(),
                    special_use: r.get(4)?,
                    subscribed: r.get(5)?,
                    selectable: r.get(6)?,
                },
                state: FolderState {
                    uidvalidity: r.get(7)?,
                    uidnext: r.get(8)?,
                    highestmodseq: r.get::<_, Option<i64>>(9)?.map(|v| v as u64),
                },
                synced_at: r.get(10)?,
                total: r.get(11)?,
                unseen: r.get(12)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn folder_id(&self, account: &AccountId, name: &str) -> Result<Option<FolderId>> {
        Ok(self
            .conn()
            .query_row(
                "SELECT id FROM folders WHERE account = ?1 AND name = ?2",
                params![account.as_str(), name],
                |r| r.get(0),
            )
            .optional()?
            .map(FolderId))
    }

    pub fn folder_state(&self, folder: FolderId) -> Result<FolderState> {
        Ok(self.conn().query_row(
            "SELECT uidvalidity, uidnext, highestmodseq FROM folders WHERE id = ?1",
            [folder.0],
            |r| {
                Ok(FolderState {
                    uidvalidity: r.get(0)?,
                    uidnext: r.get(1)?,
                    highestmodseq: r.get::<_, Option<i64>>(2)?.map(|v| v as u64),
                })
            },
        )?)
    }

    /// Merkt sich den Abgleichstand (nach einem erfolgreichen Abgleich).
    pub fn set_folder_state(&self, folder: FolderId, state: FolderState, now: i64) -> Result<()> {
        self.conn().execute(
            "UPDATE folders SET uidvalidity = ?2, uidnext = ?3, highestmodseq = ?4, \
             synced_at = ?5 WHERE id = ?1",
            params![
                folder.0,
                state.uidvalidity,
                state.uidnext,
                state.highestmodseq.map(|v| v as i64),
                now
            ],
        )?;
        Ok(())
    }

    /// UIDVALIDITY hat gewechselt: alle Mails des Ordners verwerfen.
    pub fn reset_folder(&self, folder: FolderId, uidvalidity: u32) -> Result<()> {
        let bodies = self.tx(|tx| {
            let bodies = bodies_of(tx, "folder = ?1", [folder.0])?;
            tx.execute("DELETE FROM messages WHERE folder = ?1", [folder.0])?;
            tx.execute(
                "UPDATE folders SET uidvalidity = ?2, uidnext = NULL, highestmodseq = NULL \
                 WHERE id = ?1",
                params![folder.0, uidvalidity],
            )?;
            Ok(bodies)
        })?;
        self.collect_garbage(&bodies)
    }

    // --------------------------------------------------------------------------------------------
    // Mails

    /// Legt Kopfdaten an oder aktualisiert sie (eine Transaktion).
    pub fn upsert_headers(&self, folder: FolderId, headers: &[MessageHeader]) -> Result<()> {
        self.tx(|tx| {
            let mut q = tx.prepare_cached(
                "INSERT INTO messages (folder, uid, modseq, flags, seen, flagged, answered, \
                 deleted, draft, internal_date, size, date, subject, from_, sender, reply_to, \
                 to_, cc, bcc, in_reply_to, message_id, structure, has_attachments, \
                 subject_text, from_text, subject_sort, from_sort, references_, \
                 thread, thread_subject, thread_kind) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, \
                 ?17, ?18, ?19, ?20, ?21, ?22, ?23, ?24, ?25, ?26, ?27, ?28, ?29, ?30, ?31) \
                 ON CONFLICT(folder, uid) DO UPDATE SET modseq = ?3, flags = ?4, seen = ?5, \
                 flagged = ?6, answered = ?7, deleted = ?8, draft = ?9, internal_date = ?10, \
                 size = ?11, date = ?12, subject = ?13, from_ = ?14, sender = ?15, \
                 reply_to = ?16, to_ = ?17, cc = ?18, bcc = ?19, in_reply_to = ?20, \
                 message_id = ?21, structure = ?22, has_attachments = ?23, \
                 subject_text = ?24, from_text = ?25, subject_sort = ?26, from_sort = ?27, \
                 references_ = ?28, thread = ?29, thread_subject = ?30, thread_kind = ?31",
            )?;
            for h in headers {
                let e = &h.envelope;
                let t = Texts::of(e.subject.as_deref(), &e.from);
                let structure = h.structure.as_ref().map(json);
                let flags = &h.flags;
                let thread = threads::assign(
                    tx,
                    e.message_id.as_deref(),
                    e.in_reply_to.as_deref(),
                    &h.references,
                    &t.subject,
                )?;
                q.execute(params![
                    folder.0,
                    h.uid,
                    h.modseq as i64,
                    flags.join(" "),
                    has_flag(flags, "\\Seen"),
                    has_flag(flags, "\\Flagged"),
                    has_flag(flags, "\\Answered"),
                    has_flag(flags, "\\Deleted"),
                    has_flag(flags, "\\Draft"),
                    h.internal_date,
                    h.size,
                    e.date,
                    e.subject,
                    addresses(&e.from),
                    addresses(&e.sender),
                    addresses(&e.reply_to),
                    addresses(&e.to),
                    addresses(&e.cc),
                    addresses(&e.bcc),
                    e.in_reply_to,
                    e.message_id,
                    structure,
                    h.structure.as_ref().is_some_and(Part::has_attachments),
                    t.subject,
                    t.from,
                    t.subject_sort,
                    t.from_sort,
                    (!h.references.is_empty()).then(|| h.references.join(" ")),
                    thread.thread,
                    thread.subject,
                    threads::kind_number(thread.kind),
                ])?;
            }
            Ok(())
        })
    }

    /// Übernimmt Flags vom Server. Unbekannte UIDs werden übergangen; liefert die Zahl der
    /// geänderten Mails. Noch wartende eigene Änderungen (Warteschlange) bleiben obenauf: Ein
    /// Abgleich, der den Stand vor dem Ausführen holt, überschreibt sonst z. B. „gelesen“.
    pub fn update_flags(&self, folder: FolderId, updates: &[FlagUpdate]) -> Result<usize> {
        self.tx(|tx| {
            let pending = moves::pending_flags(tx, folder)?;
            if pending.is_empty() {
                return write_flags(tx, folder, updates);
            }
            let merged: Vec<FlagUpdate> = updates
                .iter()
                .map(|u| {
                    let mut flags = u.flags.clone();
                    for (_, add, remove) in pending.iter().filter(|(uid, ..)| *uid == u.uid) {
                        flags = moves::changed(&flags, add, remove);
                    }
                    FlagUpdate {
                        uid: u.uid,
                        flags,
                        modseq: u.modseq,
                    }
                })
                .collect();
            write_flags(tx, folder, &merged)
        })
    }

    /// Ändert Flags sofort im Cache (optimistisch, vor dem Server). Liefert `false`, wenn es die
    /// Mail nicht gibt.
    pub fn set_flags_local(
        &self,
        folder: FolderId,
        uid: u32,
        add: &[String],
        remove: &[String],
    ) -> Result<bool> {
        let Some(flags) = self.flags(folder, uid)? else {
            return Ok(false);
        };
        let flags = moves::changed(&flags, add, remove);
        // modseq bleibt: der Server meldet die echte Änderung beim nächsten Abgleich.
        self.tx(|tx| {
            write_flags(
                tx,
                folder,
                &[FlagUpdate {
                    uid,
                    flags,
                    modseq: 0,
                }],
            )
        })?;
        Ok(true)
    }

    /// Entfernt Mails, die es am Server nicht mehr gibt.
    pub fn remove_uids(&self, folder: FolderId, uids: &[u32]) -> Result<usize> {
        if uids.is_empty() {
            return Ok(0);
        }
        let (n, bodies) = self.tx(|tx| {
            let mut bodies = Vec::new();
            let mut n = 0;
            let mut body = tx.prepare_cached(
                "SELECT body FROM messages WHERE folder = ?1 AND uid = ?2 AND body IS NOT NULL",
            )?;
            let mut del =
                tx.prepare_cached("DELETE FROM messages WHERE folder = ?1 AND uid = ?2")?;
            for uid in uids {
                if let Some(h) = body
                    .query_row(params![folder.0, uid], |r| r.get::<_, String>(0))
                    .optional()?
                {
                    bodies.push(h);
                }
                n += del.execute(params![folder.0, uid])?;
            }
            Ok((n, bodies))
        })?;
        self.collect_garbage(&bodies)?;
        Ok(n)
    }

    /// Alle UIDs eines Ordners, aufsteigend.
    pub fn uids(&self, folder: FolderId) -> Result<Vec<u32>> {
        let conn = self.conn();
        let mut q =
            conn.prepare_cached("SELECT uid FROM messages WHERE folder = ?1 ORDER BY uid")?;
        let rows = q.query_map([folder.0], |r| r.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn max_uid(&self, folder: FolderId) -> Result<Option<u32>> {
        Ok(self.conn().query_row(
            "SELECT MAX(uid) FROM messages WHERE folder = ?1",
            [folder.0],
            |r| r.get(0),
        )?)
    }

    /// Flags einer Mail (für Tests und die Warteschlange).
    pub fn flags(&self, folder: FolderId, uid: u32) -> Result<Option<Vec<String>>> {
        Ok(self
            .conn()
            .query_row(
                "SELECT flags FROM messages WHERE folder = ?1 AND uid = ?2",
                params![folder.0, uid],
                |r| r.get::<_, String>(0),
            )
            .optional()?
            .map(|f| f.split_whitespace().map(String::from).collect()))
    }

    /// Mails ab einem Zeitpunkt (INTERNALDATE) bis zu einer Größe, deren Inhalt noch fehlt –
    /// neueste zuerst. Größere Mails (meist mit Anhängen) lädt Franko erst bei Bedarf.
    pub fn uids_without_body(
        &self,
        folder: FolderId,
        since: i64,
        max_size: u32,
    ) -> Result<Vec<u32>> {
        let conn = self.conn();
        let mut q = conn.prepare_cached(
            "SELECT uid FROM messages WHERE folder = ?1 AND body IS NULL \
             AND internal_date >= ?2 AND size <= ?3 AND deleted = 0 ORDER BY uid DESC",
        )?;
        let rows = q.query_map(params![folder.0, since, max_size], |r| r.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// UID und Flags (wie gespeichert) aller Mails eines Ordners – für den Abgleich ohne
    /// CONDSTORE.
    pub fn uid_flags(&self, folder: FolderId) -> Result<Vec<(u32, String)>> {
        let conn = self.conn();
        let mut q =
            conn.prepare_cached("SELECT uid, flags FROM messages WHERE folder = ?1 ORDER BY uid")?;
        let rows = q.query_map([folder.0], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Legt den vollständigen Inhalt einer Mail ab.
    pub fn set_body(&self, folder: FolderId, uid: u32, raw: &[u8]) -> Result<()> {
        let hash = self.blobs.put(raw)?;
        self.conn().execute(
            "UPDATE messages SET body = ?3 WHERE folder = ?1 AND uid = ?2",
            params![folder.0, uid, hash],
        )?;
        Ok(())
    }

    /// Vollständiger Inhalt, falls geladen.
    pub fn body(&self, folder: FolderId, uid: u32) -> Result<Option<Vec<u8>>> {
        let hash: Option<String> = self
            .conn()
            .query_row(
                "SELECT body FROM messages WHERE folder = ?1 AND uid = ?2",
                params![folder.0, uid],
                |r| r.get(0),
            )
            .optional()?
            .flatten();
        let Some(h) = hash else {
            return Ok(None);
        };
        let bytes = self.blobs.get(&h)?;
        if bytes.is_none() {
            // Datei weg (Cache geleert): als „nicht geladen“ markieren, damit sie neu kommt.
            self.conn().execute(
                "UPDATE messages SET body = NULL WHERE folder = ?1 AND uid = ?2",
                params![folder.0, uid],
            )?;
        }
        Ok(bytes)
    }

    /// Nachrichtenliste eines Ordners, neueste zuerst (Seite für Seite).
    pub fn messages(
        &self,
        folder: FolderId,
        offset: u32,
        limit: u32,
    ) -> Result<Vec<MessageSummary>> {
        let ids = self.message_ids(&[folder], ListQuery::default())?;
        let start = (offset as usize).min(ids.len());
        let end = start.saturating_add(limit as usize).min(ids.len());
        self.summaries(&ids[start..end])
    }

    /// IDs aller Mails der Ordner in Listenreihenfolge. Die Liste hält nur diese IDs und liest
    /// die sichtbaren Zeilen mit [`Store::summaries`] nach.
    pub fn message_ids(&self, folders: &[FolderId], query: ListQuery) -> Result<Vec<i64>> {
        self.list_ids(folders, query, "", &[])
    }

    /// Wie [`Store::message_ids`] mit einer zusätzlichen Bedingung (`extra` beginnt mit `AND`).
    fn list_ids(
        &self,
        folders: &[FolderId],
        query: ListQuery,
        extra: &str,
        params: &[&dyn rusqlite::ToSql],
    ) -> Result<Vec<i64>> {
        if folders.is_empty() {
            return Ok(Vec::new());
        }
        let (asc, desc) = if query.reverse {
            ("DESC", "ASC")
        } else {
            ("ASC", "DESC")
        };
        let order = match query.sort {
            SortKey::Date => format!("internal_date {desc}, uid {desc}"),
            SortKey::From => format!("from_sort {asc}, internal_date DESC, uid DESC"),
            SortKey::Subject => format!("subject_sort {asc}, internal_date DESC, uid DESC"),
            SortKey::Size => format!("size {desc}, internal_date DESC, uid DESC"),
        };
        let mut filter = String::new();
        if query.unread {
            filter.push_str(" AND seen = 0");
        }
        if query.flagged {
            filter.push_str(" AND flagged = 1");
        }
        if query.attachments {
            filter.push_str(" AND has_attachments = 1");
        }
        if let Some(since) = query.since {
            filter.push_str(&format!(" AND internal_date >= {since}"));
        }
        filter.push_str(extra);
        let list = folders
            .iter()
            .map(|f| f.0.to_string())
            .collect::<Vec<_>>()
            .join(",");
        let sql = format!(
            "SELECT id FROM messages WHERE {shown} AND deleted = 0{filter} \
             ORDER BY {order}",
            shown = shown_in(&list)
        );
        let conn = self.conn();
        let mut q = conn.prepare_cached(&sql)?;
        let rows = q.query_map(params, |r| r.get::<_, i64>(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Alle Mails dieser Ordner mit ihrer Konversation (ohne gelöschte), nur Zahlen: genug, um
    /// eine Ansicht zusammenzufassen.
    pub fn thread_marks(&self, folders: &[FolderId]) -> Result<Vec<ThreadMark>> {
        let conn = self.conn();
        const COLUMNS: &str = "id, internal_date, seen, flagged, has_attachments, thread, \
                               thread_subject, thread_kind";
        let mut out = Vec::new();
        for folder in folders {
            // Zwei Abfragen statt `OR`: So genügt der ersten der Index.
            for shown in [
                "INDEXED BY messages_threads WHERE folder = ?1 AND moving_to IS NULL",
                "WHERE moving_to = ?1",
            ] {
                let mut q = conn.prepare_cached(&format!(
                    "SELECT {COLUMNS} FROM messages {shown} AND deleted = 0"
                ))?;
                let rows = q.query_map([folder.0], |r| {
                    Ok(ThreadMark {
                        folder: *folder,
                        seen: r.get(2)?,
                        flagged: r.get(3)?,
                        has_attachments: r.get(4)?,
                        internal_date: r.get(1)?,
                        mail: franko_core::thread::Mail {
                            id: r.get(0)?,
                            date: r.get::<_, Option<i64>>(1)?.unwrap_or(0),
                            thread: r.get(5)?,
                            subject: r.get(6)?,
                            kind: threads::kind_of(r.get(7)?),
                        },
                    })
                })?;
                for row in rows {
                    out.push(row?);
                }
            }
        }
        Ok(out)
    }

    /// Betreff und Absender dieser Mails (Beschriftung sichtbarer Konversationen).
    pub fn titles(&self, ids: &[i64]) -> Result<Vec<(i64, String, String)>> {
        let conn = self.conn();
        let mut q =
            conn.prepare_cached("SELECT subject_text, from_text FROM messages WHERE id = ?1")?;
        let mut out = Vec::with_capacity(ids.len());
        for id in ids {
            let row = q
                .query_row([id], |r| {
                    Ok((
                        *id,
                        r.get::<_, Option<String>>(0)?.unwrap_or_default(),
                        r.get::<_, Option<String>>(1)?.unwrap_or_default(),
                    ))
                })
                .optional()?;
            out.extend(row);
        }
        Ok(out)
    }

    /// Alle Mails dieser Ordner mit ihren Verweisen im Klartext (ohne gelöschte), etwa um die
    /// Zuordnung nachzurechnen. Ansichten nehmen [`Store::thread_marks`].
    pub fn thread_rows(&self, folders: &[FolderId]) -> Result<Vec<ThreadRow>> {
        if folders.is_empty() {
            return Ok(Vec::new());
        }
        let list = folders
            .iter()
            .map(|f| f.0.to_string())
            .collect::<Vec<_>>()
            .join(",");
        let sql = format!(
            "SELECT id, COALESCE(moving_to, folder), message_id, in_reply_to, references_, \
             subject_text, from_text, internal_date, seen, flagged, has_attachments \
             FROM messages WHERE {shown} AND deleted = 0",
            shown = shown_in(&list)
        );
        let conn = self.conn();
        let mut q = conn.prepare(&sql)?;
        let rows = q.query_map([], |r| {
            let references: Option<String> = r.get(4)?;
            Ok(ThreadRow {
                id: r.get(0)?,
                folder: FolderId(r.get(1)?),
                message_id: r.get(2)?,
                in_reply_to: r.get(3)?,
                references: references
                    .map(|v| v.split_whitespace().map(str::to_owned).collect())
                    .unwrap_or_default(),
                subject_text: r.get::<_, Option<String>>(5)?.unwrap_or_default(),
                from_text: r.get::<_, Option<String>>(6)?.unwrap_or_default(),
                internal_date: r.get(7)?,
                seen: r.get(8)?,
                flagged: r.get(9)?,
                has_attachments: r.get(10)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Ungelesene Mails eines Ordners mit einer UID über `after`, aufsteigend, höchstens
    /// `limit` (Benachrichtigungen, M14). Mails, die gerade weggeschoben werden, zählen nicht.
    pub fn unseen_after(
        &self,
        folder: FolderId,
        after: u32,
        limit: usize,
    ) -> Result<Vec<MessageSummary>> {
        let ids: Vec<i64> = {
            let conn = self.conn();
            let mut q = conn.prepare_cached(
                "SELECT id FROM messages WHERE folder = ?1 AND uid > ?2 AND seen = 0 \
                 AND moving_to IS NULL ORDER BY uid LIMIT ?3",
            )?;
            let rows = q.query_map(params![folder.0, after, limit as i64], |r| r.get(0))?;
            rows.collect::<rusqlite::Result<_>>()?
        };
        self.summaries(&ids)
    }

    /// Welche dieser Mails sind noch da und ungelesen? Mails, die gerade weggeschoben werden,
    /// zählen nicht (Benachrichtigungen zurücknehmen).
    pub fn unseen_of(&self, ids: &[i64]) -> Result<Vec<i64>> {
        let conn = self.conn();
        let mut q = conn.prepare_cached(
            "SELECT 1 FROM messages WHERE id = ?1 AND seen = 0 AND moving_to IS NULL",
        )?;
        let mut unseen = Vec::new();
        for id in ids {
            if q.exists([id])? {
                unseen.push(*id);
            }
        }
        Ok(unseen)
    }

    /// Zeilen zu IDs, in derselben Reihenfolge; unbekannte IDs fallen weg.
    pub fn summaries(&self, ids: &[i64]) -> Result<Vec<MessageSummary>> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let list = ids.iter().map(i64::to_string).collect::<Vec<_>>().join(",");
        let sql = format!(
            "SELECT id, folder, uid, flags, seen, flagged, subject, from_, date, internal_date, \
             size, has_attachments, body IS NOT NULL, subject_text, from_text, moving_to \
             FROM messages WHERE id IN ({list})"
        );
        let conn = self.conn();
        let mut q = conn.prepare(&sql)?;
        let rows = q.query_map([], |r| {
            let flags: String = r.get(3)?;
            let from: Option<String> = r.get(7)?;
            Ok(MessageSummary {
                id: r.get(0)?,
                folder: FolderId(r.get(1)?),
                uid: r.get(2)?,
                flags: flags.split_whitespace().map(String::from).collect(),
                seen: r.get(4)?,
                flagged: r.get(5)?,
                subject: r.get(6)?,
                from: from
                    .and_then(|f| serde_json::from_str(&f).ok())
                    .unwrap_or_default(),
                date: r.get(8)?,
                internal_date: r.get(9)?,
                size: r.get(10)?,
                has_attachments: r.get(11)?,
                has_body: r.get(12)?,
                subject_text: r.get::<_, Option<String>>(13)?.unwrap_or_default(),
                from_text: r.get::<_, Option<String>>(14)?.unwrap_or_default(),
                moving_to: r.get::<_, Option<i64>>(15)?.map(FolderId),
            })
        })?;
        let mut by_id: std::collections::HashMap<i64, MessageSummary> = rows
            .map(|r| r.map(|m| (m.id, m)))
            .collect::<rusqlite::Result<_>>()?;
        Ok(ids.iter().filter_map(|id| by_id.remove(id)).collect())
    }

    /// Gibt es in diesen Ordnern (Gesendet) eine Mail an diese Adresse (An, Cc oder Bcc)?
    /// Für die Bilder-Regel „Vertrauenswürdige Absender“.
    pub fn wrote_to(&self, folders: &[FolderId], address: &str) -> Result<bool> {
        let Some((mailbox, host)) = address.trim().rsplit_once('@') else {
            return Ok(false);
        };
        if folders.is_empty() {
            return Ok(false);
        }
        // Gespeichert als JSON wie `{"mailbox":"anna","host":"example.org"}`.
        let probe = json(&Address {
            name: None,
            mailbox: Some(mailbox.to_lowercase()),
            host: Some(host.to_lowercase()),
        });
        let probe = probe
            .trim_start_matches('{')
            .trim_end_matches('}')
            .to_owned();
        let ids = folders
            .iter()
            .map(|f| f.0.to_string())
            .collect::<Vec<_>>()
            .join(",");
        let sql = format!(
            "SELECT EXISTS (SELECT 1 FROM messages WHERE folder IN ({ids}) AND \
             (instr(lower(to_), ?1) > 0 OR instr(lower(cc), ?1) > 0 OR instr(lower(bcc), ?1) > 0))"
        );
        Ok(self.conn().query_row(&sql, params![probe], |r| r.get(0))?)
    }

    /// Eine Zeile.
    pub fn summary(&self, id: i64) -> Result<Option<MessageSummary>> {
        Ok(self.summaries(&[id])?.pop())
    }

    /// Rohmail zu einer ID, falls geladen.
    pub fn body_by_id(&self, id: i64) -> Result<Option<Vec<u8>>> {
        let at: Option<(i64, u32)> = self
            .conn()
            .query_row(
                "SELECT folder, uid FROM messages WHERE id = ?1",
                params![id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        match at {
            Some((folder, uid)) => self.body(FolderId(folder), uid),
            None => Ok(None),
        }
    }

    // --------------------------------------------------------------------------------------------
    // Offline-Warteschlange

    /// Reiht eine Aktion ein; sie bleibt, bis die Sync-Engine sie erledigt oder verwirft.
    pub fn enqueue(&self, account: &AccountId, action: &Action, now: i64) -> Result<i64> {
        let text = serde_json::to_string(action).map_err(|_| StoreError::BadAction)?;
        let conn = self.conn();
        conn.execute(
            "INSERT INTO queue (account, action, created_at) VALUES (?1, ?2, ?3)",
            params![account.as_str(), text, now],
        )?;
        Ok(conn.last_insert_rowid())
    }

    /// Wartende Aktionen eines Kontos in Reihenfolge. Unlesbare Einträge (z. B. aus einer neueren
    /// Version) bleiben liegen und werden übersprungen.
    /// Ein Eintrag der Warteschlange in seinem aktuellen Stand (`None`: gestrichen).
    pub fn queued_entry(&self, id: i64) -> Result<Option<QueuedAction>> {
        let conn = self.conn();
        let row: Option<(String, u32)> = conn
            .query_row(
                "SELECT action, attempts FROM queue WHERE id = ?1",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        Ok(row.and_then(|(text, attempts)| {
            serde_json::from_str(&text).ok().map(|action| QueuedAction {
                id,
                action,
                attempts,
            })
        }))
    }

    pub fn queued(&self, account: &AccountId) -> Result<Vec<QueuedAction>> {
        let conn = self.conn();
        let mut q = conn.prepare_cached(
            "SELECT id, action, attempts FROM queue WHERE account = ?1 ORDER BY id",
        )?;
        let rows = q.query_map([account.as_str()], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, u32>(2)?,
            ))
        })?;
        let mut out = Vec::new();
        for row in rows {
            let (id, text, attempts) = row?;
            match serde_json::from_str(&text) {
                Ok(action) => out.push(QueuedAction {
                    id,
                    action,
                    attempts,
                }),
                Err(_) => tracing::warn!(id, "Eintrag der Warteschlange unlesbar, übersprungen"),
            }
        }
        Ok(out)
    }

    /// Aktion erledigt oder verworfen.
    pub fn dequeue(&self, id: i64) -> Result<()> {
        self.conn()
            .execute("DELETE FROM queue WHERE id = ?1", [id])?;
        self.release_held()
    }

    /// Fehlversuch merken (die Aktion bleibt in der Warteschlange).
    pub fn queue_failed(&self, id: i64, error: &str) -> Result<()> {
        self.conn().execute(
            "UPDATE queue SET attempts = attempts + 1, last_error = ?2 WHERE id = ?1",
            params![id, error],
        )?;
        Ok(())
    }

    // --------------------------------------------------------------------------------------------
    // Aufräumen

    /// Entfernt alles zu einem Konto (Konto gelöscht oder Cache geleert).
    pub fn delete_account(&self, account: &AccountId) -> Result<()> {
        let bodies = self.tx(|tx| {
            let bodies = bodies_of(
                tx,
                "folder IN (SELECT id FROM folders WHERE account = ?1)",
                [account.as_str()],
            )?;
            tx.execute("DELETE FROM folders WHERE account = ?1", [account.as_str()])?;
            threads::forget_unused(tx)?;
            tx.execute("DELETE FROM queue WHERE account = ?1", [account.as_str()])?;
            Ok(bodies)
        })?;
        self.collect_garbage(&bodies)
    }

    /// Konto aus Franko entfernt (M13): alles aus [`Store::delete_account`] und dazu der
    /// Postausgang des Kontos (ohne Konto lässt er sich nicht mehr senden).
    pub fn remove_account(&self, account: &AccountId) -> Result<()> {
        self.conn()
            .execute("DELETE FROM outbox WHERE account = ?1", [account.as_str()])?;
        self.delete_account(account)
    }

    /// Leert den Cache eines Kontos: Ordner, Mails, Inhalte und Index. Warteschlange,
    /// Postausgang und lokale Entwürfe bleiben – sie sind noch nicht auf dem Server (M14).
    pub fn clear_cache(&self, account: &AccountId) -> Result<()> {
        let bodies = self.tx(|tx| {
            let bodies = bodies_of(
                tx,
                "folder IN (SELECT id FROM folders WHERE account = ?1)",
                [account.as_str()],
            )?;
            tx.execute("DELETE FROM folders WHERE account = ?1", [account.as_str()])?;
            threads::forget_unused(tx)?;
            Ok(bodies)
        })?;
        self.collect_garbage(&bodies)
    }

    /// Löscht Inhalts-Dateien, auf die keine Mail mehr verweist.
    fn collect_garbage(&self, hashes: &[String]) -> Result<()> {
        for h in hashes {
            // Auch ein wartendes `Append` (Übertragen in ein anderes Konto) braucht den Inhalt.
            let used: bool = self.conn().query_row(
                "SELECT EXISTS(SELECT 1 FROM messages WHERE body = ?1)
                     OR EXISTS(SELECT 1 FROM queue WHERE instr(action, ?1) > 0)",
                [h],
                |r| r.get(0),
            )?;
            if !used {
                self.blobs.delete(h)?;
            }
        }
        Ok(())
    }
}

/// Bedingung „erscheint in einem dieser Ordner“ (Liste von IDs): im echten Ordner ohne
/// laufendes Verschieben oder als Ziel eines Verschiebens.
fn shown_in(list: &str) -> String {
    format!("((folder IN ({list}) AND moving_to IS NULL) OR moving_to IN ({list}))")
}

fn bodies_of<P: rusqlite::Params>(tx: &Transaction<'_>, filter: &str, p: P) -> Result<Vec<String>> {
    let mut q = tx.prepare(&format!(
        "SELECT DISTINCT body FROM messages WHERE body IS NOT NULL AND {filter}"
    ))?;
    let rows = q.query_map(p, |r| r.get(0))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Dekodierte Texte einer Zeile für Anzeige und Sortierung.
struct Texts {
    subject: String,
    from: String,
    subject_sort: String,
    from_sort: String,
}

impl Texts {
    fn of(subject: Option<&str>, from: &[Address]) -> Self {
        let subject = subject.map(franko_mime::decode_text).unwrap_or_default();
        let from = from
            .iter()
            .map(|a| {
                franko_mime::Mailbox::new(
                    a.name.as_deref().map(franko_mime::decode_text).as_deref(),
                    a.email().as_deref(),
                )
                .short()
                .to_owned()
            })
            .collect::<Vec<_>>()
            .join(", ");
        Texts {
            subject_sort: franko_mime::fold(franko_mime::base_subject(&subject)),
            from_sort: franko_mime::fold(&from),
            subject,
            from,
        }
    }
}

/// Füllt die Texte für Zeilen aus älteren Caches (vor Schema 2).
fn backfill_texts(conn: &mut Connection) -> Result<()> {
    let todo: Vec<(i64, Option<String>, Option<String>)> = {
        let mut q =
            conn.prepare("SELECT id, subject, from_ FROM messages WHERE subject_text IS NULL")?;
        q.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
            .collect::<rusqlite::Result<_>>()?
    };
    if todo.is_empty() {
        return Ok(());
    }
    let tx = conn.transaction()?;
    {
        let mut q = tx.prepare(
            "UPDATE messages SET subject_text = ?2, from_text = ?3, subject_sort = ?4, \
             from_sort = ?5 WHERE id = ?1",
        )?;
        for (id, subject, from) in &todo {
            let from: Vec<Address> = from
                .as_deref()
                .and_then(|f| serde_json::from_str(f).ok())
                .unwrap_or_default();
            let t = Texts::of(subject.as_deref(), &from);
            q.execute(params![id, t.subject, t.from, t.subject_sort, t.from_sort])?;
        }
    }
    tx.commit()?;
    tracing::info!(zeilen = todo.len(), "Listentexte nachgetragen");
    Ok(())
}

fn json<T: serde::Serialize>(value: &T) -> String {
    // Serialisieren eigener Strukturen ohne Maps mit Nicht-String-Schlüsseln scheitert nicht.
    serde_json::to_string(value).unwrap_or_default()
}

fn addresses(list: &[Address]) -> Option<String> {
    (!list.is_empty()).then(|| json(&list))
}

/// Schreibt Flags in die Zeilen eines Ordners; liefert die Zahl der geänderten Mails.
fn write_flags(tx: &Transaction<'_>, folder: FolderId, updates: &[FlagUpdate]) -> Result<usize> {
    let mut q = tx.prepare_cached(
        "UPDATE messages SET flags = ?3, seen = ?4, flagged = ?5, answered = ?6, \
             deleted = ?7, draft = ?8, modseq = MAX(modseq, ?9) \
             WHERE folder = ?1 AND uid = ?2",
    )?;
    let mut n = 0;
    for u in updates {
        let f = &u.flags;
        n += q.execute(params![
            folder.0,
            u.uid,
            f.join(" "),
            has_flag(f, "\\Seen"),
            has_flag(f, "\\Flagged"),
            has_flag(f, "\\Answered"),
            has_flag(f, "\\Deleted"),
            has_flag(f, "\\Draft"),
            u.modseq as i64,
        ])?;
    }
    Ok(n)
}

#[cfg(test)]
mod tests;
