//! Schema und Migrationen. Die Version steht in `PRAGMA user_version`; jede Migration läuft in
//! einer eigenen Transaktion. Ein Cache von einer neueren Version wird nicht angefasst.

use rusqlite::Connection;

use crate::{Result, StoreError};

const MIGRATIONS: &[&str] = &[
    // 1 – M03: Ordner, Mails, Warteschlange
    r"
    CREATE TABLE folders (
        id            INTEGER PRIMARY KEY,
        account       TEXT    NOT NULL,
        name          TEXT    NOT NULL,
        delimiter     TEXT,
        attributes    TEXT    NOT NULL DEFAULT '',
        special_use   TEXT,
        subscribed    INTEGER NOT NULL DEFAULT 0,
        selectable    INTEGER NOT NULL DEFAULT 1,
        uidvalidity   INTEGER,
        uidnext       INTEGER,
        highestmodseq INTEGER,
        synced_at     INTEGER,
        UNIQUE (account, name)
    );
    CREATE TABLE messages (
        id              INTEGER PRIMARY KEY,
        folder          INTEGER NOT NULL REFERENCES folders(id) ON DELETE CASCADE,
        uid             INTEGER NOT NULL,
        modseq          INTEGER NOT NULL DEFAULT 0,
        flags           TEXT    NOT NULL DEFAULT '',
        seen            INTEGER NOT NULL DEFAULT 0,
        flagged         INTEGER NOT NULL DEFAULT 0,
        answered        INTEGER NOT NULL DEFAULT 0,
        deleted         INTEGER NOT NULL DEFAULT 0,
        draft           INTEGER NOT NULL DEFAULT 0,
        internal_date   INTEGER,
        size            INTEGER NOT NULL DEFAULT 0,
        date            TEXT,
        subject         TEXT,
        from_           TEXT,
        sender          TEXT,
        reply_to        TEXT,
        to_             TEXT,
        cc              TEXT,
        bcc             TEXT,
        in_reply_to     TEXT,
        message_id      TEXT,
        structure       TEXT,
        has_attachments INTEGER NOT NULL DEFAULT 0,
        body            TEXT,
        UNIQUE (folder, uid)
    );
    CREATE INDEX messages_by_date ON messages (folder, internal_date DESC);
    CREATE INDEX messages_unseen ON messages (folder) WHERE seen = 0 AND deleted = 0;
    CREATE INDEX messages_body ON messages (body) WHERE body IS NOT NULL;
    CREATE TABLE queue (
        id         INTEGER PRIMARY KEY,
        account    TEXT    NOT NULL,
        action     TEXT    NOT NULL,
        created_at INTEGER NOT NULL,
        attempts   INTEGER NOT NULL DEFAULT 0,
        last_error TEXT
    );
    ",
    // 2 – M04: dekodierte Texte für Liste und Sortierung (gefüllt beim Schreiben; ältere Zeilen
    // füllt `backfill_texts` nach dem Öffnen).
    r"
    ALTER TABLE messages ADD COLUMN subject_text TEXT;
    ALTER TABLE messages ADD COLUMN from_text TEXT;
    ALTER TABLE messages ADD COLUMN subject_sort TEXT;
    ALTER TABLE messages ADD COLUMN from_sort TEXT;
    CREATE INDEX messages_by_from ON messages (folder, from_sort, internal_date DESC, uid DESC);
    CREATE INDEX messages_by_subject ON messages (folder, subject_sort, internal_date DESC, uid DESC);
    CREATE INDEX messages_by_size ON messages (folder, size DESC, internal_date DESC, uid DESC);
    ",
    // 3 – M06: `References` für Konversationen (Message-IDs, durch Leerzeichen getrennt). Ältere
    // Zeilen bleiben leer, bis der Ordner neu abgeglichen wird; `In-Reply-To` und Betreff
    // tragen bis dahin.
    r"
    ALTER TABLE messages ADD COLUMN references_ TEXT;
    ",
    // 4 – M08: Verschieben, bevor der Server es getan hat. Die Zeile bleibt im echten Ordner,
    // erscheint aber im Ziel; `moving_entry` ist ihr Eintrag in der Warteschlange. Nummern der
    // Warteschlange werden nie wiederverwendet (`AUTOINCREMENT`): Die Engine meldet einen
    // Eintrag als erledigt, der inzwischen gestrichen sein kann – seine Nummer darf dann
    // keinem neueren gehören.
    r"
    ALTER TABLE messages ADD COLUMN moving_to INTEGER;
    ALTER TABLE messages ADD COLUMN moving_entry INTEGER;
    CREATE INDEX messages_moving ON messages (moving_to) WHERE moving_to IS NOT NULL;
    CREATE TABLE queue_new (
        id         INTEGER PRIMARY KEY AUTOINCREMENT,
        account    TEXT    NOT NULL,
        action     TEXT    NOT NULL,
        created_at INTEGER NOT NULL,
        attempts   INTEGER NOT NULL DEFAULT 0,
        last_error TEXT
    );
    INSERT INTO queue_new (id, account, action, created_at, attempts, last_error)
        SELECT id, account, action, created_at, attempts, last_error FROM queue;
    DROP TABLE queue;
    ALTER TABLE queue_new RENAME TO queue;
    ",
    // 5 – M09: Volltextindex. Texte gefaltet (klein, ohne diakritische Zeichen); `indexed`:
    // 0 noch nicht, 1 nur Kopf (Inhalt fehlt), 2 vollständig (verschlüsselt: ohne Text). Ältere
    // Zeilen holt der Hintergrund-Indexer nach.
    r"
    CREATE VIRTUAL TABLE search USING fts5(
        sender, recipients, subject, body,
        tokenize = 'unicode61 remove_diacritics 0',
        prefix = '2 3'
    );
    ALTER TABLE messages ADD COLUMN indexed INTEGER NOT NULL DEFAULT 0;
    CREATE INDEX messages_to_index ON messages (id)
        WHERE indexed = 0 OR (indexed = 1 AND body IS NOT NULL);
    CREATE TRIGGER messages_unindex AFTER DELETE ON messages BEGIN
        DELETE FROM search WHERE rowid = old.id;
    END;
    ",
    // 6 – M10: Postausgang, lokale Entwürfe (mit Dateien) und Inhalte wartender `Append`s
    // (Gesendet, Entwürfe). Alles in der Datenbank, weil `blobs/` als Cache geleert werden darf.
    r"
    CREATE TABLE outbox (
        id              INTEGER PRIMARY KEY,
        account         TEXT    NOT NULL,
        draft           TEXT,
        sender          TEXT    NOT NULL,
        recipients      TEXT    NOT NULL,
        raw             BLOB    NOT NULL,
        copy            BLOB,
        sent_folder     TEXT,
        after           TEXT    NOT NULL DEFAULT '[]',
        subject         TEXT    NOT NULL DEFAULT '',
        recipients_text TEXT    NOT NULL DEFAULT '',
        created         INTEGER NOT NULL,
        not_before      INTEGER NOT NULL,
        attempts        INTEGER NOT NULL DEFAULT 0,
        error           TEXT,
        permanent       INTEGER NOT NULL DEFAULT 0,
        sending         INTEGER NOT NULL DEFAULT 0
    );
    CREATE TABLE drafts (
        id      TEXT    PRIMARY KEY,
        data    TEXT    NOT NULL,
        updated INTEGER NOT NULL
    );
    CREATE TABLE draft_files (
        draft TEXT    NOT NULL REFERENCES drafts(id) ON DELETE CASCADE,
        file  INTEGER NOT NULL,
        name  TEXT    NOT NULL,
        mime  TEXT    NOT NULL,
        data  BLOB    NOT NULL,
        PRIMARY KEY (draft, file)
    );
    CREATE TABLE held (
        key  TEXT PRIMARY KEY,
        data BLOB NOT NULL
    );
    ",
    // 7 – vor 1.0: Konversationen beim Schreiben zuordnen (`threads.rs`); ältere Zeilen füllt
    // `threads::fill` in derselben Transaktion. Der Index enthält alles, was eine Ansicht zum
    // Zusammenfassen braucht, damit sie die breiten Zeilen nicht liest.
    r"
    ALTER TABLE messages ADD COLUMN thread INTEGER;
    ALTER TABLE messages ADD COLUMN thread_subject INTEGER NOT NULL DEFAULT 0;
    ALTER TABLE messages ADD COLUMN thread_kind INTEGER NOT NULL DEFAULT 0;
    CREATE TABLE thread_refs (ref INTEGER PRIMARY KEY, thread INTEGER NOT NULL);
    CREATE INDEX thread_refs_by_thread ON thread_refs (thread);
    CREATE INDEX messages_by_thread ON messages (thread) WHERE thread IS NOT NULL;
    CREATE INDEX messages_threads ON messages (folder, moving_to, deleted, internal_date, seen,
        flagged, has_attachments, thread, thread_subject, thread_kind);
    ",
    // 8 – Listentexte mit Zeilenumbrüchen oder anderen Steuerzeichen verwerfen; `backfill_texts`
    // berechnet sie nach dem Öffnen neu, jetzt einzeilig.
    r"
    UPDATE messages SET subject_text = NULL
    WHERE subject_text GLOB '*[' || char(1) || '-' || char(31) || char(127, 8232, 8233) || ']*'
       OR from_text GLOB '*[' || char(1) || '-' || char(31) || char(127, 8232, 8233) || ']*';
    ",
];

/// Schema, ab dem Mails ihre Konversation kennen.
const THREADS: usize = 7;

/// Neueste Schema-Version.
pub(crate) const VERSION: i64 = MIGRATIONS.len() as i64;

pub(crate) fn migrate(conn: &mut Connection) -> Result<()> {
    let current: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    if current > VERSION {
        return Err(StoreError::TooNew {
            found: current,
            supported: VERSION,
        });
    }
    for (i, sql) in MIGRATIONS.iter().enumerate().skip(current as usize) {
        let tx = conn.transaction()?;
        tx.execute_batch(sql)?;
        if i + 1 == THREADS {
            crate::threads::fill(&tx)?;
        }
        tx.pragma_update(None, "user_version", i as i64 + 1)?;
        tx.commit()?;
        tracing::info!(version = i + 1, "Cache-Schema aktualisiert");
    }
    Ok(())
}
