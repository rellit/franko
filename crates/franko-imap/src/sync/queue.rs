//! Offline-Warteschlange abspielen: jede Aktion steht schon im Cache und wird jetzt am Server
//! nachgeholt. Ist der Ordner neu aufgebaut (andere UIDVALIDITY) oder die Mail weg, wird die
//! Aktion verworfen.

use franko_core::account::AccountId;
use franko_core::action::Action;
use franko_core::roles::SpecialRole;
use franko_store::Store;

use super::{Caps, SyncError};
use crate::command::Command;
use crate::error::ImapError;
use crate::proto::SelectInfo;
use crate::response::Status;
use crate::session::Session;

/// Nach so vielen abgelehnten Versuchen wird eine Aktion verworfen.
const MAX_ATTEMPTS: u32 = 5;

/// Flags müssen Atome sein (RFC 3501), sonst landen sie nicht im Befehl.
fn valid_flag(flag: &str) -> bool {
    let name = flag.strip_prefix('\\').unwrap_or(flag);
    !name.is_empty()
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'$' | b'_' | b'-' | b'.'))
}

/// Ergebnis von [`replay`].
#[derive(Debug, Default)]
pub(crate) struct Replayed {
    /// Erledigte Aktionen.
    pub done: usize,
    /// Ordnerliste geändert (Sonderordner, angelegt, umbenannt …): neu holen.
    pub folders: bool,
    /// Ordner, deren Inhalt sich geändert hat: danach abgleichen.
    pub touched: Vec<String>,
}

fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

/// Wie oft eine Runde neu eingereihte Aktionen nachholt, bevor der nächste Anlass sie bringt.
const PASSES: usize = 8;

/// Spielt alle Aktionen eines Kontos ab. Während des Abspielens eingereihte Aktionen (der Nutzer
/// handelt weiter) laufen in derselben Runde mit; gestrichene oder geänderte Einträge werden
/// unmittelbar vor der Ausführung neu gelesen.
pub(crate) async fn replay(
    s: &mut Session,
    store: &Store,
    account: &AccountId,
    caps: Caps,
) -> Result<Replayed, SyncError> {
    let mut out = Replayed::default();
    let mut seen = std::collections::HashSet::new();
    for _ in 0..PASSES {
        let fresh: Vec<i64> = store
            .queued(account)?
            .into_iter()
            .map(|e| e.id)
            .filter(|id| seen.insert(*id))
            .collect();
        if fresh.is_empty() {
            break;
        }
        for id in fresh {
            let Some(entry) = store.queued_entry(id)? else {
                continue;
            };
            replay_one(s, store, account, caps, entry, &mut out).await?;
        }
    }
    Ok(out)
}

async fn replay_one(
    s: &mut Session,
    store: &Store,
    account: &AccountId,
    caps: Caps,
    entry: franko_store::QueuedAction,
    out: &mut Replayed,
) -> Result<(), SyncError> {
    {
        let mut new_uid = None;
        let result = match &entry.action {
            Action::SetFlags {
                folder,
                uidvalidity,
                uid,
                add,
                remove,
            } => set_flags(s, folder, *uidvalidity, *uid, add, remove).await,
            Action::SetSpecialUse { folder, attribute } => {
                set_special_use(s, caps, folder, attribute).await
            }
            Action::Move {
                folder,
                uidvalidity,
                uid,
                target,
                add,
                remove,
            } => move_mail(s, caps, folder, *uidvalidity, *uid, target, add, remove)
                .await
                .map(|(o, u)| {
                    new_uid = u;
                    o
                }),
            Action::Copy {
                folder,
                uidvalidity,
                uid,
                target,
            } => copy_mail(s, folder, *uidvalidity, *uid, target).await,
            Action::Expunge {
                folder,
                uidvalidity,
                uid,
            } => expunge(s, caps, folder, *uidvalidity, *uid).await,
            Action::Append {
                folder,
                blob,
                flags,
                internal_date,
            } => match store.blob(blob)? {
                Some(raw) => append(s, folder, flags, *internal_date, &raw).await,
                None => Ok(Outcome::Discard("Inhalt nicht im Cache")),
            },
            Action::RemoveDraft { folder, message_id } => {
                remove_draft(s, caps, folder, message_id).await
            }
            Action::MarkAllSeen {
                folder,
                uidvalidity,
            } => whole_folder(s, folder, *uidvalidity, "+FLAGS.SILENT (\\Seen)", false).await,
            Action::Empty {
                folder,
                uidvalidity,
            } => whole_folder(s, folder, *uidvalidity, "+FLAGS.SILENT (\\Deleted)", true).await,
            Action::CreateFolder { name } => create_folder(s, name).await,
            Action::RenameFolder { from, to } => rename_folder(s, from, to).await,
            Action::DeleteFolder { name } => delete_folder(s, name).await,
            Action::Subscribe { name, on } => subscribe(s, name, *on).await.map(|()| Outcome::Done),
        };
        match result {
            Ok(Outcome::Done) => {
                if matches!(entry.action, Action::Move { .. }) {
                    store.finish_move(account, entry.id, &entry.action, new_uid, now())?;
                } else {
                    store.dequeue(entry.id)?;
                }
                out.done += 1;
                out.folders |= entry.action.changes_folder_list();
                for f in entry.action.touched_folders() {
                    if !out.touched.iter().any(|t| t == f) {
                        out.touched.push(f.to_owned());
                    }
                }
            }
            Ok(Outcome::Discard(why)) => {
                tracing::info!(
                    id = entry.id,
                    aktion = entry.action.label(),
                    why,
                    "Aktion verworfen"
                );
                if matches!(entry.action, Action::Move { .. }) {
                    store.abandon_move(account, &entry.action)?;
                }
                store.dequeue(entry.id)?;
                // Der Cache zeigte schon das Ergebnis: mit dem Server abgleichen.
                for f in entry.action.touched_folders() {
                    if !out.touched.iter().any(|t| t == f) {
                        out.touched.push(f.to_owned());
                    }
                }
            }
            Err(ImapError::Command { command, text }) => {
                if entry.attempts + 1 >= MAX_ATTEMPTS {
                    tracing::warn!(id = entry.id, %command, "Aktion nach mehreren Versuchen verworfen");
                    if matches!(entry.action, Action::Move { .. }) {
                        store.abandon_move(account, &entry.action)?;
                    }
                    store.dequeue(entry.id)?;
                } else {
                    store.queue_failed(entry.id, &format!("{command}: {text}"))?;
                }
            }
            Err(e) => return Err(e.into()),
        }
    }
    Ok(())
}

/// `SETMETADATA <ordner> (/private/specialuse "\Sent")`. Ohne METADATA oder bei Ablehnung
/// verworfen: Die Zuordnung in Franko gilt trotzdem, nur andere Programme sehen sie nicht.
async fn set_special_use(
    s: &mut Session,
    caps: Caps,
    folder: &str,
    attribute: &str,
) -> Result<Outcome, ImapError> {
    let Some(role) = SpecialRole::from_attribute(attribute) else {
        return Ok(Outcome::Discard("unbekanntes Attribut"));
    };
    if !caps.metadata {
        return Ok(Outcome::Discard("Server ohne METADATA"));
    }
    // Das Attribut ist eine feste Konstante; im Quoted-String wird der Backslash verdoppelt.
    let value = role.attribute().replace('\\', "\\\\");
    let cmd = Command::new("SETMETADATA")
        .astring(folder)
        .raw(&format!("(/private/specialuse \"{value}\")"));
    let done = s.run(cmd).await?;
    if done.status.status != Status::Ok {
        tracing::warn!("Sonderordner am Server abgelehnt");
        return Ok(Outcome::Discard("vom Server abgelehnt"));
    }
    Ok(Outcome::Done)
}

enum Outcome {
    Done,
    Discard(&'static str),
}

/// Ordner wählen und prüfen, dass er nicht neu aufgebaut wurde.
async fn select(
    s: &mut Session,
    folder: &str,
    uidvalidity: u32,
) -> Result<Option<Outcome>, ImapError> {
    let mut info = SelectInfo::default();
    let status = s
        .run_each(Command::new("SELECT").astring(folder), |r| {
            info.note(&r);
        })
        .await?;
    if status.status != Status::Ok {
        return Ok(Some(Outcome::Discard("Ordner fehlt")));
    }
    if info.uidvalidity != Some(uidvalidity) {
        return Ok(Some(Outcome::Discard("Ordner neu aufgebaut")));
    }
    Ok(None)
}

/// Neue UID aus `COPYUID <uidvalidity> <alt> <neu>` (RFC 4315), für genau eine Mail.
fn copyuid(code: Option<&crate::response::Code>) -> Option<u32> {
    let code = code?;
    if code.name != "COPYUID" {
        return None;
    }
    code.args.split_whitespace().nth(2)?.parse().ok()
}

/// Verschieben: Flags setzen, dann `UID MOVE` bzw. `UID COPY` + `\Deleted` + `UID EXPUNGE`.
/// Liefert die neue UID, wenn der Server sie meldet.
#[allow(clippy::too_many_arguments)]
async fn move_mail(
    s: &mut Session,
    caps: Caps,
    folder: &str,
    uidvalidity: u32,
    uid: u32,
    target: &str,
    add: &[String],
    remove: &[String],
) -> Result<(Outcome, Option<u32>), ImapError> {
    if !add.iter().chain(remove).all(|f| valid_flag(f)) {
        return Ok((Outcome::Discard("ungültiges Flag"), None));
    }
    if let Some(o) = select(s, folder, uidvalidity).await? {
        return Ok((o, None));
    }
    if !exists(s, uid).await? {
        return Ok((Outcome::Discard("Mail nicht mehr da"), None));
    }
    store_flags(s, uid, add, remove).await?;
    let mut new_uid = None;
    let status = if caps.move_ {
        s.run_each(
            Command::new("UID MOVE")
                .raw(&uid.to_string())
                .astring(target),
            |r| {
                if let Some(st) = r.status() {
                    new_uid = new_uid.or(copyuid(st.code.as_ref()));
                }
            },
        )
        .await?
    } else {
        s.run(
            Command::new("UID COPY")
                .raw(&uid.to_string())
                .astring(target),
        )
        .await?
        .status
    };
    if status.status != Status::Ok {
        return Ok((Outcome::Discard("Ziel abgelehnt"), None));
    }
    new_uid = new_uid.or(copyuid(status.code.as_ref()));
    if !caps.move_ {
        store_flags(s, uid, &["\\Deleted".to_owned()], &[]).await?;
        if caps.uidplus {
            s.run_ok(Command::new("UID EXPUNGE").raw(&uid.to_string()))
                .await?;
        }
    }
    Ok((Outcome::Done, new_uid))
}

/// Gibt es die UID im gewählten Ordner noch?
async fn exists(s: &mut Session, uid: u32) -> Result<bool, ImapError> {
    let done = s
        .run_ok(Command::new("UID SEARCH").raw(&format!("UID {uid}")))
        .await?;
    Ok(done.untagged.iter().any(|r| {
        let line = String::from_utf8_lossy(r.bytes());
        line.trim_end()
            .strip_prefix("* SEARCH")
            .is_some_and(|rest| rest.split_whitespace().any(|n| n == uid.to_string()))
    }))
}

async fn store_flags(
    s: &mut Session,
    uid: u32,
    add: &[String],
    remove: &[String],
) -> Result<(), ImapError> {
    for (sign, flags) in [('+', add), ('-', remove)] {
        if flags.is_empty() {
            continue;
        }
        let cmd = Command::new("UID STORE")
            .raw(&format!("{uid} {sign}FLAGS.SILENT ({})", flags.join(" ")));
        s.run_ok(cmd).await?;
    }
    Ok(())
}

async fn copy_mail(
    s: &mut Session,
    folder: &str,
    uidvalidity: u32,
    uid: u32,
    target: &str,
) -> Result<Outcome, ImapError> {
    if let Some(o) = select(s, folder, uidvalidity).await? {
        return Ok(o);
    }
    if !exists(s, uid).await? {
        return Ok(Outcome::Discard("Mail nicht mehr da"));
    }
    let done = s
        .run(
            Command::new("UID COPY")
                .raw(&uid.to_string())
                .astring(target),
        )
        .await?;
    if done.status.status != Status::Ok {
        return Ok(Outcome::Discard("Ziel abgelehnt"));
    }
    Ok(Outcome::Done)
}

/// Endgültig löschen. Ohne UIDPLUS bleibt die Mail als gelöscht markiert: ein `EXPUNGE` nähme
/// auch Mails mit, die ein anderes Programm nur markiert hat.
async fn expunge(
    s: &mut Session,
    caps: Caps,
    folder: &str,
    uidvalidity: u32,
    uid: u32,
) -> Result<Outcome, ImapError> {
    if let Some(o) = select(s, folder, uidvalidity).await? {
        return Ok(o);
    }
    store_flags(s, uid, &["\\Deleted".to_owned()], &[]).await?;
    if caps.uidplus {
        s.run_ok(Command::new("UID EXPUNGE").raw(&uid.to_string()))
            .await?;
    }
    Ok(Outcome::Done)
}

/// Entwurf mit dieser Message-ID löschen (gibt es ihn nicht mehr, ist nichts zu tun).
async fn remove_draft(
    s: &mut Session,
    caps: Caps,
    folder: &str,
    message_id: &str,
) -> Result<Outcome, ImapError> {
    let status = s.run(Command::new("SELECT").astring(folder)).await?;
    if status.status.status != Status::Ok {
        return Ok(Outcome::Discard("Ordner fehlt"));
    }
    let mut uids: Vec<u32> = Vec::new();
    s.run_each_ok(
        Command::new("UID SEARCH")
            .raw("HEADER Message-ID")
            .string(format!("<{message_id}>").as_bytes()),
        |r| {
            if let Some(found) = crate::proto::search(&r) {
                uids.extend(found);
            }
        },
    )
    .await?;
    if uids.is_empty() {
        return Ok(Outcome::Done);
    }
    let set = uids
        .iter()
        .map(u32::to_string)
        .collect::<Vec<_>>()
        .join(",");
    s.run_ok(Command::new("UID STORE").raw(&format!("{set} +FLAGS.SILENT (\\Deleted)")))
        .await?;
    if caps.uidplus {
        s.run_ok(Command::new("UID EXPUNGE").raw(&set)).await?;
    }
    Ok(Outcome::Done)
}

/// Ganzer Ordner: Flags für `1:*`, beim Leeren danach `EXPUNGE`.
async fn whole_folder(
    s: &mut Session,
    folder: &str,
    uidvalidity: u32,
    store: &str,
    expunge: bool,
) -> Result<Outcome, ImapError> {
    if let Some(o) = select(s, folder, uidvalidity).await? {
        return Ok(o);
    }
    s.run_ok(Command::new("UID STORE").raw(&format!("1:* {store}")))
        .await?;
    if expunge {
        s.run_ok(Command::new("EXPUNGE")).await?;
    }
    Ok(Outcome::Done)
}

/// `APPEND` mit Flags und Eingangsdatum.
async fn append(
    s: &mut Session,
    folder: &str,
    flags: &[String],
    internal_date: Option<i64>,
    raw: &[u8],
) -> Result<Outcome, ImapError> {
    let flags: Vec<&String> = flags.iter().filter(|f| valid_flag(f)).collect();
    let mut cmd = Command::new("APPEND").astring(folder).raw(&format!(
        "({})",
        flags
            .iter()
            .map(|f| f.as_str())
            .collect::<Vec<_>>()
            .join(" ")
    ));
    if let Some(t) = internal_date {
        cmd = cmd.raw(&format!("\"{}\"", imap_date_time(t)));
    }
    let done = s.run(cmd.string(raw)).await?;
    if done.status.status != Status::Ok {
        return Ok(Outcome::Discard("Ziel abgelehnt"));
    }
    Ok(Outcome::Done)
}

/// `16-Dec-2026 08:15:00 +0000` (RFC 3501 `date-time`) aus Unix-Sekunden.
fn imap_date_time(t: i64) -> String {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let days = t.div_euclid(86_400);
    let secs = t.rem_euclid(86_400);
    // Tage seit 1970 → Datum (Howard Hinnant, „civil_from_days“).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{day:02}-{}-{year:04} {:02}:{:02}:{:02} +0000",
        MONTHS[(month - 1) as usize],
        secs / 3600,
        secs % 3600 / 60,
        secs % 60
    )
}

async fn create_folder(s: &mut Session, name: &str) -> Result<Outcome, ImapError> {
    let done = s.run(Command::new("CREATE").astring(name)).await?;
    if done.status.status != Status::Ok && !done.status.code_is("ALREADYEXISTS") {
        return Ok(Outcome::Discard("Anlegen abgelehnt"));
    }
    subscribe(s, name, true).await?;
    Ok(Outcome::Done)
}

async fn rename_folder(s: &mut Session, from: &str, to: &str) -> Result<Outcome, ImapError> {
    let done = s
        .run(Command::new("RENAME").astring(from).astring(to))
        .await?;
    if done.status.status != Status::Ok {
        return Ok(Outcome::Discard("Umbenennen abgelehnt"));
    }
    subscribe(s, from, false).await?;
    subscribe(s, to, true).await?;
    Ok(Outcome::Done)
}

async fn delete_folder(s: &mut Session, name: &str) -> Result<Outcome, ImapError> {
    // Ein gewählter Ordner lässt sich bei manchen Servern nicht löschen.
    let _ = s.run(Command::new("UNSELECT")).await;
    let done = s.run(Command::new("DELETE").astring(name)).await?;
    if done.status.status != Status::Ok {
        return Ok(Outcome::Discard("Löschen abgelehnt"));
    }
    subscribe(s, name, false).await?;
    Ok(Outcome::Done)
}

/// Abonnieren bzw. abbestellen; eine Ablehnung (schon abonniert) ist kein Fehler.
async fn subscribe(s: &mut Session, name: &str, on: bool) -> Result<(), ImapError> {
    let cmd = if on { "SUBSCRIBE" } else { "UNSUBSCRIBE" };
    let _ = s.run(Command::new(cmd).astring(name)).await?;
    Ok(())
}

async fn set_flags(
    s: &mut Session,
    folder: &str,
    uidvalidity: u32,
    uid: u32,
    add: &[String],
    remove: &[String],
) -> Result<Outcome, ImapError> {
    if !add.iter().chain(remove).all(|f| valid_flag(f)) {
        return Ok(Outcome::Discard("ungültiges Flag"));
    }
    let mut info = SelectInfo::default();
    let status = s
        .run_each(Command::new("SELECT").astring(folder), |r| {
            info.note(&r);
        })
        .await?;
    if status.status != Status::Ok {
        return Ok(Outcome::Discard("Ordner fehlt"));
    }
    if info.uidvalidity != Some(uidvalidity) {
        return Ok(Outcome::Discard("Ordner neu aufgebaut"));
    }
    // STORE auf eine gelöschte UID ist kein Fehler (RFC 3501) – die Aktion verpufft dann.
    for (sign, flags) in [('+', add), ('-', remove)] {
        if flags.is_empty() {
            continue;
        }
        let cmd = Command::new("UID STORE")
            .raw(&format!("{uid} {sign}FLAGS.SILENT ({})", flags.join(" ")));
        s.run_ok(cmd).await?;
    }
    Ok(Outcome::Done)
}

#[cfg(test)]
mod tests {
    #[test]
    fn date_time_for_append() {
        assert_eq!(super::imap_date_time(0), "01-Jan-1970 00:00:00 +0000");
        assert_eq!(
            super::imap_date_time(1_797_379_200 + 3 * 3600 + 61),
            "16-Dec-2026 03:01:01 +0000"
        );
        assert_eq!(
            super::imap_date_time(951_782_400),
            "29-Feb-2000 00:00:00 +0000"
        );
    }

    #[test]
    fn copyuid_gives_the_new_uid() {
        let code = |args: &str| crate::response::Code {
            name: "COPYUID".into(),
            args: args.into(),
        };
        assert_eq!(super::copyuid(Some(&code("7 3 42"))), Some(42));
        assert_eq!(super::copyuid(Some(&code("7 3:4 42:43"))), None);
        assert_eq!(super::copyuid(None), None);
    }

    #[test]
    fn flags_are_atoms() {
        assert!(super::valid_flag("\\Seen"));
        assert!(super::valid_flag("$Work"));
        assert!(!super::valid_flag("a b"));
        assert!(!super::valid_flag("x)"));
        assert!(!super::valid_flag("\\"));
    }
}
