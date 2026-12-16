//! Postausgang, lokale Entwürfe und bekannte Adressen (M10).
//!
//! Was noch hinaus muss (Postausgang, Anhänge von Entwürfen, Inhalte wartender `Append`s für
//! Gesendet und Entwürfe), liegt in der Datenbank – nicht in `blobs/`, das als Cache geleert
//! werden darf.

use franko_core::account::AccountId;
use franko_core::action::Action;
use rusqlite::{OptionalExtension, params};

use crate::moves::enqueue_in;
use crate::{Result, Store, StoreError};

/// Eine neue Mail für den Postausgang.
#[derive(Debug, Clone, Default)]
pub struct NewOutgoing<'a> {
    pub account: Option<&'a AccountId>,
    /// Lokaler Entwurf, aus dem die Mail stammt (für Rückgängig und Bearbeiten). Er wird nach
    /// dem Versand gelöscht.
    pub draft: Option<&'a str>,
    pub sender: &'a str,
    pub recipients: &'a [String],
    /// Was verschickt wird (ohne Bcc-Kopfzeile).
    pub raw: &'a [u8],
    /// Kopie für Gesendet und deren Ziel; `None` = keine Kopie.
    pub copy: Option<(&'a [u8], &'a str)>,
    /// Aktionen nach dem Versand (z. B. `\Answered` am Original, alten Entwurf löschen).
    pub after: &'a [Action],
    pub subject: &'a str,
    /// Empfänger zum Anzeigen.
    pub recipients_text: &'a str,
    pub now: i64,
    /// Frühester Versand (Senden verzögern).
    pub not_before: i64,
}

/// Eine Mail, die jetzt verschickt wird.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutboxItem {
    pub id: i64,
    pub sender: String,
    pub recipients: Vec<String>,
    pub raw: Vec<u8>,
    /// Bisherige Versuche (für den Abstand zum nächsten).
    pub attempts: i64,
}

/// Eine Zeile des Postausgangs zum Anzeigen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutboxSummary {
    pub id: i64,
    pub account: AccountId,
    pub draft: Option<String>,
    pub subject: String,
    pub recipients_text: String,
    pub created: i64,
    pub not_before: i64,
    pub attempts: i64,
    pub error: Option<String>,
    /// Kein automatischer Versuch mehr (der Nutzer muss eingreifen).
    pub permanent: bool,
    pub sending: bool,
}

/// Datei eines lokalen Entwurfs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DraftFile {
    pub file: i64,
    pub name: String,
    pub mime: String,
    pub data: Vec<u8>,
}

/// Eine Adresse aus den Mails im Cache (Vervollständigung beim Verfassen).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KnownAddress {
    pub name: Option<String>,
    /// Klein geschrieben.
    pub email: String,
    pub count: i64,
}

/// Meldung für Mails, deren Versand mitten drin abbrach (Absturz): Ob sie angekommen sind, weiß
/// niemand; automatisch erneut senden könnte sie doppelt zustellen. Gespeichert wird sie wie die
/// übrigen Versandfehler in der Sprache der Oberfläche.
pub const INTERRUPTED: &str = "Versand unterbrochen – unklar, ob die Mail angekommen ist. Prüfe es und sende sie bei Bedarf erneut.";

impl Store {
    // --------------------------------------------------------------------------------------------
    // Postausgang

    /// Legt eine Mail in den Postausgang.
    pub fn outbox_add(&self, m: &NewOutgoing<'_>) -> Result<i64> {
        let account = m.account.ok_or(StoreError::BadAction)?;
        let recipients = serde_json::to_string(m.recipients).map_err(|_| StoreError::BadAction)?;
        let after = serde_json::to_string(m.after).map_err(|_| StoreError::BadAction)?;
        let conn = self.conn();
        conn.execute(
            "INSERT INTO outbox (account, draft, sender, recipients, raw, copy, sent_folder, \
             after, subject, recipients_text, created, not_before) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
            params![
                account.as_str(),
                m.draft,
                m.sender,
                recipients,
                m.raw,
                m.copy.map(|(c, _)| c),
                m.copy.map(|(_, f)| f),
                after,
                m.subject,
                m.recipients_text,
                m.now,
                m.not_before,
            ],
        )?;
        Ok(conn.last_insert_rowid())
    }

    /// Nimmt die fälligen Mails eines Kontos zum Versand (markiert sie als „wird gesendet“).
    /// Eine Mail kann so nie zweimal gleichzeitig hinausgehen.
    pub fn outbox_claim(&self, account: &AccountId, now: i64) -> Result<Vec<OutboxItem>> {
        self.tx(|tx| {
            let mut q = tx.prepare(
                "SELECT id, sender, recipients, raw, attempts FROM outbox \
                 WHERE account = ?1 AND sending = 0 AND permanent = 0 AND not_before <= ?2 \
                 ORDER BY id",
            )?;
            let rows = q.query_map(params![account.as_str(), now], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, Vec<u8>>(3)?,
                    r.get::<_, i64>(4)?,
                ))
            })?;
            let mut out = Vec::new();
            for row in rows {
                let (id, sender, recipients, raw, attempts) = row?;
                out.push(OutboxItem {
                    id,
                    sender,
                    recipients: serde_json::from_str(&recipients).unwrap_or_default(),
                    raw,
                    attempts,
                });
            }
            drop(q);
            for item in &out {
                tx.execute("UPDATE outbox SET sending = 1 WHERE id = ?1", [item.id])?;
            }
            Ok(out)
        })
    }

    /// Verschickt: Kopie für Gesendet und Folgeaktionen einreihen, lokalen Entwurf löschen,
    /// Zeile entfernen – alles in einer Transaktion.
    pub fn outbox_sent(&self, id: i64, now: i64) -> Result<()> {
        self.tx(|tx| {
            let row: Option<SentRow> = tx
                .query_row(
                    "SELECT account, draft, copy, sent_folder, after FROM outbox WHERE id = ?1",
                    [id],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
                )
                .optional()?;
            let Some((account, draft, copy, sent_folder, after)) = row else {
                return Ok(());
            };
            if let (Some(copy), Some(folder)) = (copy, sent_folder) {
                let key = hold(tx, &copy)?;
                enqueue_in(
                    tx,
                    &account,
                    &Action::Append {
                        folder,
                        blob: key,
                        flags: vec!["\\Seen".to_owned()],
                        internal_date: Some(now),
                    },
                    now,
                )?;
            }
            let after: Vec<Action> = serde_json::from_str(&after).unwrap_or_default();
            for action in &after {
                enqueue_in(tx, &account, action, now)?;
            }
            if let Some(draft) = draft {
                tx.execute("DELETE FROM drafts WHERE id = ?1", [&draft])?;
            }
            tx.execute("DELETE FROM outbox WHERE id = ?1", [id])?;
            Ok(())
        })
    }

    /// Versand fehlgeschlagen: Meldung merken; vorübergehende Fehler ab `retry_at` erneut.
    pub fn outbox_failed(
        &self,
        id: i64,
        error: &str,
        permanent: bool,
        retry_at: i64,
    ) -> Result<()> {
        self.conn().execute(
            "UPDATE outbox SET sending = 0, attempts = attempts + 1, error = ?2, \
             permanent = ?3, not_before = ?4 WHERE id = ?1",
            params![id, error, permanent, retry_at],
        )?;
        Ok(())
    }

    /// Nimmt eine Mail aus dem Postausgang (Rückgängig, Bearbeiten, Löschen). `None`, wenn sie
    /// gerade gesendet wird oder schon weg ist; sonst der Schlüssel ihres Entwurfs.
    pub fn outbox_take(&self, id: i64) -> Result<Option<Option<String>>> {
        self.tx(|tx| {
            let row: Option<Option<String>> = tx
                .query_row(
                    "SELECT draft FROM outbox WHERE id = ?1 AND sending = 0",
                    [id],
                    |r| r.get(0),
                )
                .optional()?;
            if row.is_some() {
                tx.execute("DELETE FROM outbox WHERE id = ?1", [id])?;
            }
            Ok(row)
        })
    }

    /// Jetzt erneut versuchen (auch nach einem dauerhaften Fehler).
    pub fn outbox_retry(&self, id: i64, now: i64) -> Result<()> {
        self.conn().execute(
            "UPDATE outbox SET permanent = 0, not_before = ?2 WHERE id = ?1 AND sending = 0",
            params![id, now],
        )?;
        Ok(())
    }

    /// Verbindung wieder da: Mails eines Kontos, die nach einem vorübergehenden Fehler warten,
    /// sind sofort fällig (verzögerte Mails behalten ihre Frist). Liefert die Anzahl.
    pub fn outbox_wake(&self, account: &AccountId, now: i64) -> Result<usize> {
        Ok(self.conn().execute(
            "UPDATE outbox SET not_before = ?2 WHERE account = ?1 AND sending = 0 \
             AND permanent = 0 AND attempts > 0 AND not_before > ?2",
            params![account.as_str(), now],
        )?)
    }

    /// Alle Mails im Postausgang, älteste zuerst.
    pub fn outbox_list(&self) -> Result<Vec<OutboxSummary>> {
        let conn = self.conn();
        let mut q = conn.prepare(
            "SELECT id, account, draft, subject, recipients_text, created, not_before, attempts, \
             error, permanent, sending FROM outbox ORDER BY id",
        )?;
        let rows = q.query_map([], |r| {
            Ok(OutboxSummary {
                id: r.get(0)?,
                account: AccountId::new(r.get::<_, String>(1)?),
                draft: r.get(2)?,
                subject: r.get(3)?,
                recipients_text: r.get(4)?,
                created: r.get(5)?,
                not_before: r.get(6)?,
                attempts: r.get(7)?,
                error: r.get(8)?,
                permanent: r.get(9)?,
                sending: r.get(10)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Beim Start: Mails, deren Versand ein Absturz unterbrach, warten auf den Nutzer
    /// ([`INTERRUPTED`]) statt automatisch erneut zu gehen.
    pub fn outbox_recover(&self) -> Result<usize> {
        Ok(self.conn().execute(
            "UPDATE outbox SET sending = 0, permanent = 1, error = ?1 WHERE sending = 1",
            [franko_core::i18n::tr(INTERRUPTED)],
        )?)
    }

    // --------------------------------------------------------------------------------------------
    // Inhalte wartender `Append`s

    /// Legt Inhalt für ein `Append` in der Datenbank ab und reiht es ein.
    pub fn queue_append(
        &self,
        account: &AccountId,
        folder: &str,
        raw: &[u8],
        flags: &[String],
        now: i64,
    ) -> Result<i64> {
        self.tx(|tx| {
            let key = hold(tx, raw)?;
            enqueue_in(
                tx,
                account.as_str(),
                &Action::Append {
                    folder: folder.to_owned(),
                    blob: key,
                    flags: flags.to_vec(),
                    internal_date: Some(now),
                },
                now,
            )
        })
    }

    /// Inhalt aus `held` (siehe [`Store::queue_append`]).
    pub(crate) fn held(&self, key: &str) -> Result<Option<Vec<u8>>> {
        Ok(self
            .conn()
            .query_row("SELECT data FROM held WHERE key = ?1", [key], |r| r.get(0))
            .optional()?)
    }

    /// Entfernt Inhalte, auf die kein `Append` mehr wartet.
    pub(crate) fn release_held(&self) -> Result<()> {
        self.conn().execute(
            "DELETE FROM held WHERE NOT EXISTS \
             (SELECT 1 FROM queue WHERE instr(queue.action, held.key) > 0)",
            [],
        )?;
        Ok(())
    }

    // --------------------------------------------------------------------------------------------
    // Lokale Entwürfe

    /// Sichert den Zustand eines Verfassen-Fensters (Text als JSON, vom Aufrufer bestimmt).
    pub fn draft_save(&self, id: &str, data: &str, now: i64) -> Result<()> {
        self.conn().execute(
            "INSERT INTO drafts (id, data, updated) VALUES (?1, ?2, ?3) \
             ON CONFLICT(id) DO UPDATE SET data = ?2, updated = ?3",
            params![id, data, now],
        )?;
        Ok(())
    }

    pub fn draft(&self, id: &str) -> Result<Option<String>> {
        Ok(self
            .conn()
            .query_row("SELECT data FROM drafts WHERE id = ?1", [id], |r| r.get(0))
            .optional()?)
    }

    /// Entwürfe, die zu keinem Fenster mehr gehören, weil Franko nicht ordentlich beendet wurde
    /// (ohne die, die im Postausgang warten) – zum Wiederherstellen beim Start.
    pub fn open_drafts(&self) -> Result<Vec<(String, String)>> {
        let conn = self.conn();
        let mut q = conn.prepare(
            "SELECT id, data FROM drafts WHERE id NOT IN \
             (SELECT draft FROM outbox WHERE draft IS NOT NULL) ORDER BY updated",
        )?;
        let rows = q.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Löscht einen lokalen Entwurf mit seinen Dateien.
    pub fn draft_delete(&self, id: &str) -> Result<()> {
        self.conn()
            .execute("DELETE FROM drafts WHERE id = ?1", [id])?;
        Ok(())
    }

    /// Legt eine Datei zu einem Entwurf ab (legt den Entwurf bei Bedarf an).
    pub fn draft_file_put(&self, id: &str, file: &DraftFile, now: i64) -> Result<()> {
        self.tx(|tx| {
            tx.execute(
                "INSERT OR IGNORE INTO drafts (id, data, updated) VALUES (?1, '{}', ?2)",
                params![id, now],
            )?;
            tx.execute(
                "INSERT OR REPLACE INTO draft_files (draft, file, name, mime, data) \
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![id, file.file, file.name, file.mime, file.data],
            )?;
            Ok(())
        })
    }

    pub fn draft_file_remove(&self, id: &str, file: i64) -> Result<()> {
        self.conn().execute(
            "DELETE FROM draft_files WHERE draft = ?1 AND file = ?2",
            params![id, file],
        )?;
        Ok(())
    }

    pub fn draft_files(&self, id: &str) -> Result<Vec<DraftFile>> {
        let conn = self.conn();
        let mut q = conn.prepare(
            "SELECT file, name, mime, data FROM draft_files WHERE draft = ?1 ORDER BY file",
        )?;
        let rows = q.query_map([id], |r| {
            Ok(DraftFile {
                file: r.get(0)?,
                name: r.get(1)?,
                mime: r.get(2)?,
                data: r.get(3)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    // --------------------------------------------------------------------------------------------
    // Bekannte Adressen

    /// Adressen aus Absender, An und Cc aller Mails im Cache, häufigste zuerst.
    pub fn known_addresses(&self, limit: usize) -> Result<Vec<KnownAddress>> {
        let conn = self.conn();
        let mut q = conn.prepare(
            "WITH a(v) AS ( \
                 SELECT j.value FROM messages, json_each(messages.from_) j \
                     WHERE messages.from_ IS NOT NULL \
                 UNION ALL SELECT j.value FROM messages, json_each(messages.to_) j \
                     WHERE messages.to_ IS NOT NULL \
                 UNION ALL SELECT j.value FROM messages, json_each(messages.cc) j \
                     WHERE messages.cc IS NOT NULL) \
             SELECT lower(json_extract(v, '$.mailbox') || '@' || json_extract(v, '$.host')) AS e, \
                    max(json_extract(v, '$.name')), count(*) AS n \
             FROM a WHERE json_extract(v, '$.mailbox') IS NOT NULL \
                 AND json_extract(v, '$.host') IS NOT NULL \
             GROUP BY e ORDER BY n DESC, e LIMIT ?1",
        )?;
        let rows = q.query_map([limit as i64], |r| {
            Ok(KnownAddress {
                email: r.get(0)?,
                name: r
                    .get::<_, Option<String>>(1)?
                    .filter(|n| !n.trim().is_empty()),
                count: r.get(2)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
}

/// Konto, Entwurf, Kopie, Gesendet-Ordner, Folgeaktionen (JSON).
type SentRow = (
    String,
    Option<String>,
    Option<Vec<u8>>,
    Option<String>,
    String,
);

/// Inhalt in `held` ablegen; Schlüssel mit Präfix, damit er sich nie mit einer Cache-Datei
/// verwechseln lässt.
fn hold(tx: &rusqlite::Transaction<'_>, data: &[u8]) -> Result<String> {
    let key = format!("held-{}", crate::blob::hash(data));
    tx.execute(
        "INSERT OR IGNORE INTO held (key, data) VALUES (?1, ?2)",
        params![key, data],
    )?;
    Ok(key)
}
