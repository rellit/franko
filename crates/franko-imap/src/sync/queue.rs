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
    /// Ordnerattribute geändert: Ordnerliste neu holen.
    pub folders: bool,
}

/// Spielt alle Aktionen eines Kontos ab.
pub(crate) async fn replay(
    s: &mut Session,
    store: &Store,
    account: &AccountId,
    caps: Caps,
) -> Result<Replayed, SyncError> {
    let mut out = Replayed::default();
    for entry in store.queued(account)? {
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
        };
        match result {
            Ok(Outcome::Done) => {
                store.dequeue(entry.id)?;
                out.done += 1;
                out.folders |= matches!(entry.action, Action::SetSpecialUse { .. });
            }
            Ok(Outcome::Discard(why)) => {
                tracing::info!(
                    id = entry.id,
                    aktion = entry.action.label(),
                    why,
                    "Aktion verworfen"
                );
                store.dequeue(entry.id)?;
            }
            Err(ImapError::Command { command, text }) => {
                if entry.attempts + 1 >= MAX_ATTEMPTS {
                    tracing::warn!(id = entry.id, %command, "Aktion nach mehreren Versuchen verworfen");
                    store.dequeue(entry.id)?;
                } else {
                    store.queue_failed(entry.id, &format!("{command}: {text}"))?;
                }
            }
            Err(e) => return Err(e.into()),
        }
    }
    Ok(out)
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
    fn flags_are_atoms() {
        assert!(super::valid_flag("\\Seen"));
        assert!(super::valid_flag("$Work"));
        assert!(!super::valid_flag("a b"));
        assert!(!super::valid_flag("x)"));
        assert!(!super::valid_flag("\\"));
    }
}
