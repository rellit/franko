//! Zu welcher Konversation eine Mail gehört, beim Schreiben berechnet: Mails, die über
//! Message-ID, `In-Reply-To` oder `References` zusammenhängen, tragen dieselbe Nummer. Ein
//! Ordnerwechsel liest dann nur Zahlen statt aller Verweise und Betreffs.
//!
//! `thread_refs` merkt sich zu jeder gesehenen Message-ID (als Streuwert) die Nummer – auch zu
//! solchen, deren Mail fehlt; sie verbinden Antworten miteinander. Verbindet eine neue Mail
//! zwei Konversationen, bekommen beide dieselbe Nummer. Antworten ohne Verweise ordnet erst die
//! Ansicht über den Betreff zu ([`franko_core::thread::group`]).

use franko_core::thread::{ReplyKind, base_subject, message_ids};
use rusqlite::{OptionalExtension, Transaction, params};
use sha2::{Digest, Sha256};

use crate::Result;

/// Die ersten acht Byte von SHA-256; nie 0 (das heißt „keiner“).
fn hash(text: &str) -> i64 {
    let digest = Sha256::digest(text.as_bytes());
    let mut first = [0u8; 8];
    first.copy_from_slice(&digest[..8]);
    i64::from_le_bytes(first).max(i64::MIN + 1) | 1
}

/// Angaben einer Mail für ihre Zeile.
pub(crate) struct Assigned {
    /// `None`: weder Message-ID noch Verweise, die Mail steht für sich.
    pub thread: Option<i64>,
    /// Streuwert des Grundbetreffs, 0 ohne Betreff.
    pub subject: i64,
    pub kind: ReplyKind,
}

/// Ordnet eine Mail ein und legt bei Bedarf Konversationen zusammen.
pub(crate) fn assign(
    tx: &Transaction<'_>,
    message_id: Option<&str>,
    in_reply_to: Option<&str>,
    references: &[String],
    subject: &str,
) -> Result<Assigned> {
    let mut refs: Vec<i64> = references.iter().map(|r| hash(r)).collect();
    // Wie bisher zählt nur die erste Angabe in `In-Reply-To`.
    let parent = in_reply_to.and_then(|v| message_ids(v).into_iter().next());
    refs.extend(parent.as_deref().map(hash));
    let replies = !refs.is_empty();
    let own = message_id
        .map(|v| v.trim().trim_matches(|c| c == '<' || c == '>').trim())
        .filter(|v| !v.is_empty());
    refs.extend(own.map(hash));
    refs.sort_unstable();
    refs.dedup();

    let mut find = tx.prepare_cached("SELECT thread FROM thread_refs WHERE ref = ?1")?;
    let mut fresh = Vec::new();
    let mut found: Vec<i64> = Vec::new();
    for r in &refs {
        match find.query_row([r], |row| row.get(0)).optional()? {
            Some(t) if !found.contains(&t) => found.push(t),
            Some(_) => {}
            None => fresh.push(*r),
        }
    }
    let thread = found.first().or(refs.first()).copied();
    if let Some(thread) = thread {
        for other in found.iter().skip(1) {
            tx.prepare_cached("UPDATE messages SET thread = ?1 WHERE thread = ?2")?
                .execute(params![thread, other])?;
            tx.prepare_cached("UPDATE thread_refs SET thread = ?1 WHERE thread = ?2")?
                .execute(params![thread, other])?;
        }
        let mut add = tx.prepare_cached("INSERT INTO thread_refs (ref, thread) VALUES (?1, ?2)")?;
        for r in fresh {
            add.execute(params![r, thread])?;
        }
    }

    let (base, reply) = base_subject(subject);
    Ok(Assigned {
        thread,
        subject: if base.is_empty() { 0 } else { hash(&base) },
        kind: match (reply, replies) {
            (false, _) => ReplyKind::None,
            (true, true) => ReplyKind::Linked,
            (true, false) => ReplyKind::Loose,
        },
    })
}

/// Zahl in der Spalte `thread_kind`.
pub(crate) fn kind_number(kind: ReplyKind) -> i64 {
    match kind {
        ReplyKind::None => 0,
        ReplyKind::Linked => 1,
        ReplyKind::Loose => 2,
    }
}

pub(crate) fn kind_of(number: i64) -> ReplyKind {
    match number {
        1 => ReplyKind::Linked,
        2 => ReplyKind::Loose,
        _ => ReplyKind::None,
    }
}

/// Ordnet alle Mails eines älteren Caches ein (Teil der Migration auf Schema 7).
pub(crate) fn fill(tx: &Transaction<'_>) -> Result<()> {
    let ids: Vec<i64> = tx
        .prepare("SELECT id FROM messages")?
        .query_map([], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    let mut read = tx.prepare(
        "SELECT message_id, in_reply_to, references_, subject_text, subject \
         FROM messages WHERE id = ?1",
    )?;
    let mut write = tx.prepare(
        "UPDATE messages SET thread = ?2, thread_subject = ?3, thread_kind = ?4 WHERE id = ?1",
    )?;
    type Row = [Option<String>; 5];
    for id in &ids {
        let [message_id, in_reply_to, references, text, raw]: Row = read.query_row([id], |r| {
            Ok([r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?])
        })?;
        let references: Vec<String> = references
            .map(|v| v.split_whitespace().map(str::to_owned).collect())
            .unwrap_or_default();
        // Sehr alte Caches: Der dekodierte Betreff kommt erst nach den Migrationen.
        let subject = text
            .or_else(|| raw.map(|s| franko_mime::decode_text(&s)))
            .unwrap_or_default();
        let a = assign(
            tx,
            message_id.as_deref(),
            in_reply_to.as_deref(),
            &references,
            &subject,
        )?;
        write.execute(params![id, a.thread, a.subject, kind_number(a.kind)])?;
    }
    if !ids.is_empty() {
        tracing::info!(mails = ids.len(), "Konversationen nachgetragen");
    }
    Ok(())
}

/// Vergisst Verweise, zu denen es keine Mail mehr gibt (Konto entfernt, Cache geleert).
pub(crate) fn forget_unused(tx: &Transaction<'_>) -> Result<()> {
    tx.execute(
        "DELETE FROM thread_refs WHERE thread NOT IN \
         (SELECT thread FROM messages WHERE thread IS NOT NULL)",
        [],
    )?;
    Ok(())
}
