//! Server-Suche (M09): `UID SEARCH`, mit ESEARCH `UID SEARCH RETURN (ALL)`. Suchbegriffe gehen als
//! Quoted-String oder Literal hinaus und erscheinen nie im Log.

use franko_store::search::Criterion;

use super::Caps;
use crate::command::Command;
use crate::error::ImapError;
use crate::proto;
use crate::session::Session;

/// Baut den Suchbefehl.
fn command(criteria: &[Criterion], esearch: bool) -> Command {
    let mut cmd = Command::new("UID SEARCH");
    if esearch {
        cmd = cmd.raw("RETURN (ALL)");
    }
    let utf8 = criteria.iter().any(|c| match c {
        Criterion::From(v) | Criterion::To(v) | Criterion::Subject(v) | Criterion::Text(v) => {
            !v.is_ascii()
        }
        Criterion::Unseen => false,
    });
    if utf8 {
        cmd = cmd.raw("CHARSET UTF-8");
    }
    if criteria.is_empty() {
        return cmd.raw("ALL");
    }
    for c in criteria {
        cmd = match c {
            Criterion::From(v) => cmd.raw("FROM").string(v.as_bytes()),
            Criterion::To(v) => cmd
                .raw("OR TO")
                .string(v.as_bytes())
                .raw("CC")
                .string(v.as_bytes()),
            Criterion::Subject(v) => cmd.raw("SUBJECT").string(v.as_bytes()),
            Criterion::Text(v) => cmd.raw("TEXT").string(v.as_bytes()),
            Criterion::Unseen => cmd.raw("UNSEEN"),
        };
    }
    cmd
}

/// Sucht in `folder` (nur lesend gewählt) und liefert die UIDs der Treffer.
pub(crate) async fn search(
    s: &mut Session,
    folder: &str,
    criteria: &[Criterion],
    caps: Caps,
) -> Result<Vec<u32>, ImapError> {
    s.run_ok(Command::new("EXAMINE").astring(folder)).await?;
    let mut uids = Vec::new();
    s.run_each_ok(command(criteria, caps.esearch), |r| {
        if let Some(ids) = proto::search(&r).or_else(|| proto::esearch(&r)) {
            uids.extend(ids);
        }
    })
    .await?;
    uids.sort_unstable();
    uids.dedup();
    Ok(uids)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn criteria_become_search_keys_and_never_reach_the_log() {
        let cmd = command(
            &[
                Criterion::From("anna".into()),
                Criterion::To("team@beispiel.de".into()),
                Criterion::Subject("Angebot 2027".into()),
                Criterion::Text("Größe".into()),
                Criterion::Unseen,
            ],
            true,
        );
        assert_eq!(
            cmd.log_line(),
            "UID SEARCH RETURN (ALL) CHARSET UTF-8 FROM … OR TO … CC … SUBJECT … TEXT … UNSEEN"
        );
        assert_eq!(command(&[], false).log_line(), "UID SEARCH ALL");
        assert_eq!(
            command(&[Criterion::Text("rechnung".into())], false).log_line(),
            "UID SEARCH TEXT …",
            "ASCII ohne CHARSET"
        );
    }
}
