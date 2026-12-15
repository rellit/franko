//! Offline-Warteschlange abspielen: jede Aktion steht schon im Cache und wird jetzt am Server
//! nachgeholt. Ist der Ordner neu aufgebaut (andere UIDVALIDITY) oder die Mail weg, wird die
//! Aktion verworfen.

use franko_core::account::AccountId;
use franko_core::action::Action;
use franko_store::Store;

use super::SyncError;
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

/// Spielt alle Aktionen eines Kontos ab; liefert die Zahl der erledigten.
pub(crate) async fn replay(
    s: &mut Session,
    store: &Store,
    account: &AccountId,
) -> Result<usize, SyncError> {
    let mut done = 0;
    for entry in store.queued(account)? {
        let result = match &entry.action {
            Action::SetFlags {
                folder,
                uidvalidity,
                uid,
                add,
                remove,
            } => set_flags(s, folder, *uidvalidity, *uid, add, remove).await,
        };
        match result {
            Ok(Outcome::Done) => {
                store.dequeue(entry.id)?;
                done += 1;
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
    Ok(done)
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
