//! Verschieben, Kopieren und Löschen im Cache (M08).
//!
//! Eine verschobene Mail bleibt in ihrem echten Ordner (mit ihrer UID), bekommt aber `moving_to`
//! (Zielordner) und `moving_entry` (Eintrag der Warteschlange). Listen und Zähler zeigen sie schon
//! im Ziel. Hat die Engine verschoben, zieht [`Store::finish_move`] die Zeile mit der neuen UID
//! (COPYUID) in den Zielordner; ohne UIDPLUS fällt sie weg und kommt mit dem nächsten Abgleich des
//! Ziels wieder.
//!
//! Rückgängig ist dasselbe wie Verschieben zurück: [`Store::queue_move`] erkennt, ob die Mail noch
//! unterwegs ist (dann wird der Eintrag geändert oder gestrichen) oder schon am Ziel liegt (dann
//! entsteht ein neuer Eintrag). Streicht der Nutzer einen Eintrag, während die Engine ihn gerade
//! ausführt, holt [`Store::finish_move`] das nach.

use franko_core::account::AccountId;
use franko_core::action::Action;
use rusqlite::{OptionalExtension, Transaction, params};

use crate::model::{FolderId, has_flag};
use crate::{Result, Store};

/// Zeile einer Mail mit dem, was Verschieben braucht.
struct Row {
    folder: FolderId,
    uid: u32,
    flags: Vec<String>,
    moving_to: Option<FolderId>,
    moving_entry: Option<i64>,
}

fn row(tx: &Transaction<'_>, id: i64) -> Result<Option<Row>> {
    Ok(tx
        .query_row(
            "SELECT folder, uid, flags, moving_to, moving_entry FROM messages WHERE id = ?1",
            [id],
            |r| {
                let flags: String = r.get(2)?;
                Ok(Row {
                    folder: FolderId(r.get(0)?),
                    uid: r.get(1)?,
                    flags: flags.split_whitespace().map(String::from).collect(),
                    moving_to: r.get::<_, Option<i64>>(3)?.map(FolderId),
                    moving_entry: r.get(4)?,
                })
            },
        )
        .optional()?)
}

/// Name und UIDVALIDITY eines Ordners.
fn folder(tx: &Transaction<'_>, id: FolderId) -> Result<Option<(String, Option<u32>)>> {
    Ok(tx
        .query_row(
            "SELECT name, uidvalidity FROM folders WHERE id = ?1",
            [id.0],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?)
}

fn folder_id(tx: &Transaction<'_>, account: &str, name: &str) -> Result<Option<FolderId>> {
    Ok(tx
        .query_row(
            "SELECT id FROM folders WHERE account = ?1 AND name = ?2",
            params![account, name],
            |r| r.get(0).map(FolderId),
        )
        .optional()?)
}

fn queued(tx: &Transaction<'_>, entry: i64) -> Result<Option<Action>> {
    let text: Option<String> = tx
        .query_row("SELECT action FROM queue WHERE id = ?1", [entry], |r| {
            r.get(0)
        })
        .optional()?;
    Ok(text.and_then(|t| serde_json::from_str(&t).ok()))
}

pub(crate) fn enqueue_in(
    tx: &Transaction<'_>,
    account: &str,
    action: &Action,
    now: i64,
) -> Result<i64> {
    enqueue(tx, account, action, now)
}

fn enqueue(tx: &Transaction<'_>, account: &str, action: &Action, now: i64) -> Result<i64> {
    let text = serde_json::to_string(action).map_err(|_| crate::StoreError::BadAction)?;
    tx.execute(
        "INSERT INTO queue (account, action, created_at) VALUES (?1, ?2, ?3)",
        params![account, text, now],
    )?;
    Ok(tx.last_insert_rowid())
}

fn rewrite(tx: &Transaction<'_>, entry: i64, action: &Action) -> Result<()> {
    let text = serde_json::to_string(action).map_err(|_| crate::StoreError::BadAction)?;
    tx.execute(
        "UPDATE queue SET action = ?2, attempts = 0, last_error = NULL WHERE id = ?1",
        params![entry, text],
    )?;
    Ok(())
}

/// Einträge, die noch auf den alten Platz einer verschobenen Mail zeigen (während der Ausführung
/// eingereiht), auf den neuen umschreiben. Ein Verschieben, das damit schon am Ziel ist, wird zum
/// Flag-Setzen.
fn repoint(
    tx: &Transaction<'_>,
    account: &str,
    (from, uid): (&str, u32),
    (to, validity, new_uid): (&str, u32, u32),
    executed: i64,
) -> Result<()> {
    let entries: Vec<(i64, String)> = {
        let mut q =
            tx.prepare_cached("SELECT id, action FROM queue WHERE account = ?1 AND id != ?2")?;
        q.query_map(params![account, executed], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<std::result::Result<_, _>>()?
    };
    let here = |f: &String, u: &u32| f == from && *u == uid;
    for (entry, text) in entries {
        let Ok(action) = serde_json::from_str::<Action>(&text) else {
            continue;
        };
        let moved = match action {
            Action::SetFlags {
                folder,
                uid: u,
                add,
                remove,
                ..
            } if here(&folder, &u) => Some(Action::SetFlags {
                folder: to.to_owned(),
                uidvalidity: validity,
                uid: new_uid,
                add,
                remove,
            }),
            Action::Copy {
                folder,
                uid: u,
                target,
                ..
            } if here(&folder, &u) => Some(Action::Copy {
                folder: to.to_owned(),
                uidvalidity: validity,
                uid: new_uid,
                target,
            }),
            Action::Expunge { folder, uid: u, .. } if here(&folder, &u) => Some(Action::Expunge {
                folder: to.to_owned(),
                uidvalidity: validity,
                uid: new_uid,
            }),
            Action::Move {
                folder,
                uid: u,
                target,
                add,
                remove,
                ..
            } if here(&folder, &u) => {
                if target == to {
                    tx.execute(
                        "UPDATE messages SET moving_to = NULL, moving_entry = NULL \
                         WHERE moving_entry = ?1",
                        [entry],
                    )?;
                    if add.is_empty() && remove.is_empty() {
                        tx.execute("DELETE FROM queue WHERE id = ?1", [entry])?;
                        None
                    } else {
                        Some(Action::SetFlags {
                            folder: to.to_owned(),
                            uidvalidity: validity,
                            uid: new_uid,
                            add,
                            remove,
                        })
                    }
                } else {
                    Some(Action::Move {
                        folder: to.to_owned(),
                        uidvalidity: validity,
                        uid: new_uid,
                        target,
                        add,
                        remove,
                    })
                }
            }
            _ => None,
        };
        if let Some(action) = moved {
            rewrite(tx, entry, &action)?;
        }
    }
    Ok(())
}

/// Flags einer Zeile ändern (mit den abgeleiteten Spalten).
fn apply_flags(tx: &Transaction<'_>, id: i64, flags: &[String]) -> Result<()> {
    tx.execute(
        "UPDATE messages SET flags = ?2, seen = ?3, flagged = ?4, answered = ?5, deleted = ?6, \
         draft = ?7 WHERE id = ?1",
        params![
            id,
            flags.join(" "),
            has_flag(flags, "\\Seen"),
            has_flag(flags, "\\Flagged"),
            has_flag(flags, "\\Answered"),
            has_flag(flags, "\\Deleted"),
            has_flag(flags, "\\Draft"),
        ],
    )?;
    Ok(())
}

pub(crate) fn changed(flags: &[String], add: &[String], remove: &[String]) -> Vec<String> {
    let mut out: Vec<String> = flags
        .iter()
        .filter(|f| !remove.iter().any(|r| r.eq_ignore_ascii_case(f)))
        .cloned()
        .collect();
    for a in add {
        if !has_flag(&out, a) {
            out.push(a.clone());
        }
    }
    out
}

/// Wartende Flag-Änderung an einer Mail: `(uid, add, remove)`.
pub(crate) type PendingFlags = (u32, Vec<String>, Vec<String>);

/// Noch wartende Flag-Änderungen an Mails eines Ordners (aus `SetFlags` und `Move`), in der
/// Reihenfolge der Warteschlange.
pub(crate) fn pending_flags(tx: &Transaction<'_>, id: FolderId) -> Result<Vec<PendingFlags>> {
    let Some((account, name)): Option<(String, String)> = tx
        .query_row(
            "SELECT account, name FROM folders WHERE id = ?1",
            [id.0],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?
    else {
        return Ok(Vec::new());
    };
    let mut q = tx.prepare_cached("SELECT action FROM queue WHERE account = ?1 ORDER BY id")?;
    let texts: Vec<String> = q
        .query_map([account], |r| r.get(0))?
        .collect::<std::result::Result<_, _>>()?;
    Ok(texts
        .iter()
        .filter_map(|t| serde_json::from_str::<Action>(t).ok())
        .filter_map(|action| match action {
            Action::SetFlags {
                folder,
                uid,
                add,
                remove,
                ..
            }
            | Action::Move {
                folder,
                uid,
                add,
                remove,
                ..
            } if folder == name && (!add.is_empty() || !remove.is_empty()) => {
                Some((uid, add, remove))
            }
            _ => None,
        })
        .collect())
}

/// Flags zusammenführen: was zuletzt hinzukam, wird nicht mehr entfernt und umgekehrt.
fn merge(
    base_add: &mut Vec<String>,
    base_remove: &mut Vec<String>,
    add: &[String],
    remove: &[String],
) {
    for a in add {
        base_remove.retain(|r| !r.eq_ignore_ascii_case(a));
        if !has_flag(base_add, a) {
            base_add.push(a.clone());
        }
    }
    for r in remove {
        base_add.retain(|a| !a.eq_ignore_ascii_case(r));
        if !has_flag(base_remove, r) {
            base_remove.push(r.clone());
        }
    }
}

/// Was [`Store::queue_move`] getan hat.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Moved {
    /// Mail unbekannt, Ordner ohne UIDVALIDITY oder schon dort: nichts geschehen.
    Nothing,
    /// Neuer bzw. geänderter Eintrag in der Warteschlange.
    Queued,
    /// Ein noch nicht ausgeführtes Verschieben wurde gestrichen (Mail ist wieder zu Hause).
    Cancelled,
}

impl Store {
    /// Ordner, in dem eine Mail gerade erscheint (Ziel eines laufenden Verschiebens).
    pub fn shown_folder(&self, id: i64) -> Result<Option<FolderId>> {
        Ok(self
            .conn()
            .query_row(
                "SELECT COALESCE(moving_to, folder) FROM messages WHERE id = ?1",
                [id],
                |r| r.get(0).map(FolderId),
            )
            .optional()?)
    }

    /// Ändert Flags einer Mail im Cache und reiht das Setzen am Server ein – in einem Schritt,
    /// damit kein Abgleich dazwischen den alten Stand zurückschreibt. Ist die Mail unterwegs,
    /// wandern die Flags mit dem Verschieben.
    pub fn queue_flags(
        &self,
        account: &AccountId,
        id: i64,
        add: &[String],
        remove: &[String],
        now: i64,
    ) -> Result<Moved> {
        match self.shown_folder(id)? {
            Some(folder) => self.queue_move(account, id, folder, add, remove, now),
            None => Ok(Moved::Nothing),
        }
    }

    /// Verschiebt eine Mail im Cache in `target` (Ordner desselben Kontos) und reiht das
    /// Verschieben ein; `add`/`remove` ändern zugleich ihre Flags (Spam: `$Junk`). Liegt die Mail
    /// schon in `target`, werden nur die Flags geändert.
    pub fn queue_move(
        &self,
        account: &AccountId,
        id: i64,
        target: FolderId,
        add: &[String],
        remove: &[String],
        now: i64,
    ) -> Result<Moved> {
        self.tx(|tx| {
            let Some(r) = row(tx, id)? else {
                return Ok(Moved::Nothing);
            };
            let (Some((home, Some(validity))), Some((target_name, _))) =
                (folder(tx, r.folder)?, folder(tx, target)?)
            else {
                return Ok(Moved::Nothing);
            };
            let flags = changed(&r.flags, add, remove);
            let flags_changed = flags != r.flags;
            apply_flags(tx, id, &flags)?;

            // Noch unterwegs: Eintrag ändern oder streichen.
            if let Some(entry) = r.moving_entry
                && let Some(Action::Move {
                    add: mut a,
                    remove: mut rm,
                    ..
                }) = queued(tx, entry)?
            {
                merge(&mut a, &mut rm, add, remove);
                if target == r.folder {
                    tx.execute("DELETE FROM queue WHERE id = ?1", [entry])?;
                    tx.execute(
                        "UPDATE messages SET moving_to = NULL, moving_entry = NULL WHERE id = ?1",
                        [id],
                    )?;
                    // Die zusammengeführten Flags beschreiben den gewünschten Endstand gegenüber
                    // dem Server; er kennt noch keine davon.
                    if !a.is_empty() || !rm.is_empty() {
                        enqueue(
                            tx,
                            account.as_str(),
                            &Action::SetFlags {
                                folder: home,
                                uidvalidity: validity,
                                uid: r.uid,
                                add: a,
                                remove: rm,
                            },
                            now,
                        )?;
                    }
                    return Ok(Moved::Cancelled);
                }
                rewrite(
                    tx,
                    entry,
                    &Action::Move {
                        folder: home,
                        uidvalidity: validity,
                        uid: r.uid,
                        target: target_name,
                        add: a,
                        remove: rm,
                    },
                )?;
                tx.execute(
                    "UPDATE messages SET moving_to = ?2 WHERE id = ?1",
                    params![id, target.0],
                )?;
                return Ok(Moved::Queued);
            }

            if target == r.folder {
                if flags_changed {
                    enqueue(
                        tx,
                        account.as_str(),
                        &Action::SetFlags {
                            folder: home,
                            uidvalidity: validity,
                            uid: r.uid,
                            add: add.to_vec(),
                            remove: remove.to_vec(),
                        },
                        now,
                    )?;
                    return Ok(Moved::Queued);
                }
                return Ok(Moved::Nothing);
            }
            let entry = enqueue(
                tx,
                account.as_str(),
                &Action::Move {
                    folder: home,
                    uidvalidity: validity,
                    uid: r.uid,
                    target: target_name,
                    add: add.to_vec(),
                    remove: remove.to_vec(),
                },
                now,
            )?;
            tx.execute(
                "UPDATE messages SET moving_to = ?2, moving_entry = ?3 WHERE id = ?1",
                params![id, target.0, entry],
            )?;
            Ok(Moved::Queued)
        })
    }

    /// Reiht das Kopieren einer Mail ein (der Cache zeigt die Kopie nach dem Abgleich des Ziels).
    pub fn queue_copy(
        &self,
        account: &AccountId,
        id: i64,
        target: FolderId,
        now: i64,
    ) -> Result<bool> {
        self.tx(|tx| {
            let Some(r) = row(tx, id)? else {
                return Ok(false);
            };
            let (Some((home, Some(validity))), Some((target_name, _))) =
                (folder(tx, r.folder)?, folder(tx, target)?)
            else {
                return Ok(false);
            };
            if target == r.moving_to.unwrap_or(r.folder) {
                return Ok(false);
            }
            enqueue(
                tx,
                account.as_str(),
                &Action::Copy {
                    folder: home,
                    uidvalidity: validity,
                    uid: r.uid,
                    target: target_name,
                },
                now,
            )?;
            Ok(true)
        })
    }

    /// Löscht eine Mail endgültig: im Cache sofort verborgen (`\Deleted`), am Server nach dem
    /// Abspielen. Ein noch ausstehendes Verschieben wird gestrichen.
    pub fn queue_expunge(&self, account: &AccountId, id: i64, now: i64) -> Result<bool> {
        self.tx(|tx| {
            let Some(r) = row(tx, id)? else {
                return Ok(false);
            };
            let Some((home, Some(validity))) = folder(tx, r.folder)? else {
                return Ok(false);
            };
            if let Some(entry) = r.moving_entry {
                tx.execute("DELETE FROM queue WHERE id = ?1", [entry])?;
            }
            let flags = changed(&r.flags, &["\\Deleted".to_owned()], &[]);
            apply_flags(tx, id, &flags)?;
            tx.execute(
                "UPDATE messages SET moving_to = NULL, moving_entry = NULL WHERE id = ?1",
                [id],
            )?;
            enqueue(
                tx,
                account.as_str(),
                &Action::Expunge {
                    folder: home,
                    uidvalidity: validity,
                    uid: r.uid,
                },
                now,
            )?;
            Ok(true)
        })
    }

    /// Alle Mails eines Ordners als gelesen (im Cache sofort) und die Aktion einreihen. Liefert
    /// die Mails, die bis eben ungelesen waren (für Rückgängig); `None`, wenn der Ordner noch nie
    /// abgeglichen wurde (dann geschieht nichts).
    pub fn queue_mark_all_seen(
        &self,
        account: &AccountId,
        folder_id: FolderId,
        now: i64,
    ) -> Result<Option<Vec<i64>>> {
        let mut marked = Vec::new();
        let queued = self.folder_action(account, folder_id, now, |tx, name, validity| {
            let ids: Vec<(i64, String)> = {
                let mut q = tx.prepare(
                    "SELECT id, flags FROM messages WHERE folder = ?1 AND seen = 0 \
                     AND deleted = 0 AND moving_entry IS NULL",
                )?;
                q.query_map([folder_id.0], |r| Ok((r.get(0)?, r.get(1)?)))?
                    .collect::<rusqlite::Result<_>>()?
            };
            for (id, flags) in ids {
                let flags: Vec<String> = flags.split_whitespace().map(String::from).collect();
                apply_flags(tx, id, &changed(&flags, &["\\Seen".to_owned()], &[]))?;
                marked.push(id);
            }
            Ok(Action::MarkAllSeen {
                folder: name,
                uidvalidity: validity,
            })
        })?;
        Ok(queued.then_some(marked))
    }

    /// Ordner leeren (Spam, Papierkorb): im Cache sofort verborgen, am Server endgültig gelöscht.
    pub fn queue_empty(&self, account: &AccountId, folder_id: FolderId, now: i64) -> Result<bool> {
        self.folder_action(account, folder_id, now, |tx, name, validity| {
            // Was gerade erst hierher unterwegs ist, bleibt (es liegt noch woanders).
            tx.execute(
                "UPDATE messages SET deleted = 1, flags = TRIM(flags || ' \\Deleted') \
                 WHERE folder = ?1 AND moving_entry IS NULL",
                [folder_id.0],
            )?;
            Ok(Action::Empty {
                folder: name,
                uidvalidity: validity,
            })
        })
    }

    fn folder_action(
        &self,
        account: &AccountId,
        folder_id: FolderId,
        now: i64,
        local: impl FnOnce(&Transaction<'_>, String, u32) -> Result<Action>,
    ) -> Result<bool> {
        self.tx(|tx| {
            let Some((name, Some(validity))) = folder(tx, folder_id)? else {
                return Ok(false);
            };
            let action = local(tx, name, validity)?;
            enqueue(tx, account.as_str(), &action, now)?;
            Ok(true)
        })
    }

    /// Nach `MOVE` am Server (Engine): Zeile in den Zielordner holen – mit der neuen UID, sonst
    /// entfernen (der Abgleich des Ziels bringt sie wieder). Wollte der Nutzer die Mail inzwischen
    /// woanders hin (Rückgängig während des Verschiebens), wird das als neuer Eintrag nachgeholt.
    pub fn finish_move(
        &self,
        account: &AccountId,
        entry: i64,
        executed: &Action,
        new_uid: Option<u32>,
        now: i64,
    ) -> Result<()> {
        let Action::Move {
            folder: from,
            uid,
            target,
            ..
        } = executed
        else {
            return Ok(());
        };
        let bodies = self.tx(|tx| {
            let current = queued(tx, entry)?;
            tx.execute("DELETE FROM queue WHERE id = ?1", [entry])?;
            let (Some(from_id), Some(target_id)) = (
                folder_id(tx, account.as_str(), from)?,
                folder_id(tx, account.as_str(), target)?,
            ) else {
                return Ok(Vec::new());
            };
            let Some((id, moving_to, moving_entry)) = tx
                .query_row(
                    "SELECT id, moving_to, moving_entry FROM messages WHERE folder = ?1 AND uid = ?2",
                    params![from_id.0, uid],
                    |r| {
                        Ok((
                            r.get::<_, i64>(0)?,
                            r.get::<_, Option<i64>>(1)?,
                            r.get::<_, Option<i64>>(2)?,
                        ))
                    },
                )
                .optional()?
            else {
                return Ok(Vec::new());
            };
            // Während der Ausführung gestrichen und neu verschoben: Der neue Eintrag führt.
            let newer = moving_entry.filter(|e| *e != entry);
            // Wohin will der Nutzer die Mail jetzt? Gestrichen = nach Hause.
            let wanted = match &current {
                Some(Action::Move { .. }) => moving_to.map_or(from_id, FolderId),
                _ => from_id,
            };
            let Some(new_uid) = new_uid else {
                // Ohne neue UID: Zeile weg, das Ziel bringt sie beim Abgleich.
                let body: Option<String> = tx
                    .query_row("SELECT body FROM messages WHERE id = ?1", [id], |r| {
                        r.get(0)
                    })
                    .optional()?
                    .flatten();
                tx.execute("DELETE FROM messages WHERE id = ?1", [id])?;
                if wanted != target_id {
                    tracing::warn!("Rückgängig ohne UIDPLUS nicht nachholbar");
                }
                return Ok(body.into_iter().collect());
            };
            // Ein veralteter Eintrag mit derselben UID im Ziel (Abgleich war schneller) weicht.
            let stale: Option<String> = tx
                .query_row(
                    "SELECT body FROM messages WHERE folder = ?1 AND uid = ?2",
                    params![target_id.0, new_uid],
                    |r| r.get(0),
                )
                .optional()?
                .flatten();
            tx.execute(
                "DELETE FROM messages WHERE folder = ?1 AND uid = ?2",
                params![target_id.0, new_uid],
            )?;
            if newer.is_some() {
                tx.execute(
                    "UPDATE messages SET folder = ?2, uid = ?3 WHERE id = ?1",
                    params![id, target_id.0, new_uid],
                )?;
            } else {
                tx.execute(
                    "UPDATE messages SET folder = ?2, uid = ?3, moving_to = NULL, \
                     moving_entry = NULL WHERE id = ?1",
                    params![id, target_id.0, new_uid],
                )?;
            }
            if let Some((target_folder, Some(validity))) = folder(tx, target_id)? {
                repoint(
                    tx,
                    account.as_str(),
                    (from, *uid),
                    (&target_folder, validity, new_uid),
                    entry,
                )?;
            }
            if newer.is_none()
                && wanted != target_id
                && let Some((target_folder, Some(validity))) = folder(tx, target_id)?
                && let Some((wanted_name, _)) = folder(tx, wanted)?
            {
                let (add, remove) = match &current {
                    Some(Action::Move { add, remove, .. }) => (add.clone(), remove.clone()),
                    _ => (Vec::new(), Vec::new()),
                };
                let entry = enqueue(
                    tx,
                    account.as_str(),
                    &Action::Move {
                        folder: target_folder,
                        uidvalidity: validity,
                        uid: new_uid,
                        target: wanted_name,
                        add,
                        remove,
                    },
                    now,
                )?;
                tx.execute(
                    "UPDATE messages SET moving_to = ?2, moving_entry = ?3 WHERE id = ?1",
                    params![id, wanted.0, entry],
                )?;
            }
            Ok(stale.into_iter().collect())
        })?;
        self.collect_garbage(&bodies)
    }

    /// Verschieben ging nicht (Mail am Server weg): Mail bleibt, wo sie ist, bis der Abgleich sie
    /// entfernt.
    pub fn abandon_move(&self, account: &AccountId, executed: &Action) -> Result<()> {
        let Action::Move {
            folder: from, uid, ..
        } = executed
        else {
            return Ok(());
        };
        self.tx(|tx| {
            if let Some(from_id) = folder_id(tx, account.as_str(), from)? {
                tx.execute(
                    "UPDATE messages SET moving_to = NULL, moving_entry = NULL \
                     WHERE folder = ?1 AND uid = ?2",
                    params![from_id.0, uid],
                )?;
            }
            Ok(())
        })
    }

    /// Überträgt eine Mail in ein anderes Konto (Drag & Drop): reiht dort `Append` mit ihrem
    /// Inhalt ein. `false`, wenn der Inhalt (noch) nicht im Cache liegt oder das Ziel fehlt. Die
    /// Inhalts-Datei bleibt erhalten, bis das Anhängen gelaufen ist.
    pub fn queue_transfer(
        &self,
        to: &AccountId,
        id: i64,
        target: FolderId,
        flags: &[String],
        now: i64,
    ) -> Result<bool> {
        self.tx(|tx| {
            let found: Option<(Option<String>, Option<i64>)> = tx
                .query_row(
                    "SELECT body, internal_date FROM messages WHERE id = ?1",
                    [id],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()?;
            let (Some((Some(blob), internal_date)), Some((name, _))) = (found, folder(tx, target)?)
            else {
                return Ok(false);
            };
            enqueue(
                tx,
                to.as_str(),
                &Action::Append {
                    folder: name,
                    blob,
                    flags: flags.to_vec(),
                    internal_date,
                },
                now,
            )?;
            Ok(true)
        })
    }

    /// Schlüssel der Inhalts-Datei einer Mail (für `Append`).
    pub fn body_key(&self, id: i64) -> Result<Option<String>> {
        Ok(self
            .conn()
            .query_row("SELECT body FROM messages WHERE id = ?1", [id], |r| {
                r.get(0)
            })
            .optional()?
            .flatten())
    }

    /// Inhalts-Datei zu einem Schlüssel (auch Inhalte, die ein `Append` in der Datenbank hält).
    pub fn blob(&self, key: &str) -> Result<Option<Vec<u8>>> {
        if key.starts_with("held-") {
            return self.held(key);
        }
        self.blobs.get(key)
    }
}
