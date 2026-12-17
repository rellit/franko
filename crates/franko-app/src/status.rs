//! Statusleiste: was gerade passiert – je Konto, mit Ordner und Fortschritt (reine Logik).

use std::collections::BTreeMap;

use franko_core::account::{Account, AccountId};
use franko_core::i18n::{tr, trf};
use franko_imap::sync::Activity;
use franko_store::FolderId;

use crate::sync::SyncStatus;

/// Text, wenn nichts läuft.
pub const IDLE: &str = "Alles aktuell";

/// Ein Eintrag der Statusleiste.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub text: String,
    /// Etwas ist im Gang (Symbol „läuft“).
    pub busy: bool,
    /// Ein Problem (Warnfarbe).
    pub problem: bool,
}

impl Entry {
    fn busy(text: String) -> Self {
        Self {
            text,
            busy: true,
            problem: false,
        }
    }

    fn problem(text: String) -> Self {
        Self {
            text,
            busy: false,
            problem: true,
        }
    }
}

/// Einträge je Konto (in der Reihenfolge der Konten), dann der Postausgang. Leer: nichts läuft.
pub fn entries(
    accounts: &[Account],
    status: &BTreeMap<AccountId, SyncStatus>,
    activity: &BTreeMap<AccountId, Activity>,
    folder_name: &dyn Fn(FolderId) -> Option<String>,
    sending: usize,
) -> Vec<Entry> {
    let mut out = Vec::new();
    for account in accounts {
        let name = &account.display_name;
        let doing = activity
            .get(&account.id)
            .and_then(|a| activity_text(a, folder_name));
        let entry = match status.get(&account.id) {
            Some(SyncStatus::Connecting) => Some(Entry::busy(tr("Verbinde …").into())),
            Some(SyncStatus::Syncing) => Some(Entry::busy(
                doing.unwrap_or_else(|| tr("Synchronisiere …").into()),
            )),
            Some(SyncStatus::Online(_)) => doing.map(Entry::busy),
            Some(SyncStatus::Offline { .. }) => Some(Entry::problem(
                tr("Offline – Franko versucht es weiter").into(),
            )),
            Some(SyncStatus::AuthRejected) => {
                Some(Entry::problem(tr("Anmeldung abgelehnt").into()))
            }
            Some(SyncStatus::Untrusted) => Some(Entry::problem(
                tr("Zertifikat nicht vertrauenswürdig").into(),
            )),
            Some(SyncStatus::NoPassword) => {
                Some(Entry::problem(tr("Kein Passwort gespeichert").into()))
            }
            Some(SyncStatus::SignIn) => {
                Some(Entry::problem(tr("Anmeldung im Browser nötig").into()))
            }
            Some(SyncStatus::NoAccess(reason)) => Some(Entry::problem(trf(
                "Zugangsdaten nicht lesbar: {reason}",
                &[("reason", reason)],
            ))),
            None => None,
        };
        if let Some(mut e) = entry {
            e.text = format!("{name}: {}", e.text);
            out.push(e);
        }
    }
    if sending > 0 {
        out.push(Entry::busy(if sending == 1 {
            tr("Postausgang: 1 Mail wird gesendet …").into()
        } else {
            trf(
                "Postausgang: {n} Mails werden gesendet …",
                &[("n", &sending)],
            )
        }));
    }
    out
}

/// Was eine Engine gerade tut, als Text; `None` beim Warten.
pub fn activity_text(
    activity: &Activity,
    folder_name: &dyn Fn(FolderId) -> Option<String>,
) -> Option<String> {
    let name = |f: &FolderId| folder_name(*f).unwrap_or_else(|| tr("Ordner").into());
    Some(match activity {
        Activity::Waiting => return None,
        Activity::Queue => tr("Änderungen werden zum Server übertragen …").into(),
        Activity::Folder {
            folder, expected, ..
        } if *expected == 0 => trf("{folder} wird abgeglichen …", &[("folder", &name(folder))]),
        Activity::Folder {
            folder,
            fetched,
            expected,
        } => trf(
            "{folder}: {n} von {total} neuen Mails",
            &[
                ("folder", &name(folder)),
                ("n", &grouped(*fetched)),
                ("total", &grouped(*expected)),
            ],
        ),
        Activity::Prefetch {
            folder,
            done,
            total,
        } => trf(
            "{folder}: Inhalte {n} von {total} werden geladen",
            &[
                ("folder", &name(folder)),
                ("n", &grouped(*done)),
                ("total", &grouped(*total)),
            ],
        ),
        Activity::Body(folder) => trf(
            "{folder}: Mail wird geladen …",
            &[("folder", &name(folder))],
        ),
    })
}

/// Text, wenn nichts läuft, mit der Uhrzeit des letzten Abgleichs.
pub fn idle_text(last_sync: Option<&str>) -> String {
    match last_sync {
        Some(time) => trf("Alles aktuell · Stand {time}", &[("time", &time)]),
        None => tr(IDLE).to_owned(),
    }
}

/// Zahl mit Tausendertrennzeichen der Sprache: 12.345 bzw. 12,345.
pub fn grouped(n: usize) -> String {
    franko_core::i18n::number(n as u64)
}

#[cfg(test)]
mod tests {
    use super::*;
    use franko_imap::sync::PushMode;
    use std::time::Duration;

    fn account(name: &str, seed: u8) -> Account {
        Account {
            id: AccountId::from_random([seed; 8]),
            display_name: name.into(),
            ..Account::default()
        }
    }

    fn names(f: FolderId) -> Option<String> {
        match f.0 {
            1 => Some("Posteingang".into()),
            2 => Some("Archiv".into()),
            _ => None,
        }
    }

    #[test]
    fn folder_progress_and_prefetch_per_account() {
        let privat = account("Privat", 1);
        let arbeit = account("Arbeit", 2);
        let status = BTreeMap::from([
            (privat.id.clone(), SyncStatus::Syncing),
            (arbeit.id.clone(), SyncStatus::Online(PushMode::Idle)),
        ]);
        let activity = BTreeMap::from([
            (
                privat.id.clone(),
                Activity::Folder {
                    folder: FolderId(1),
                    fetched: 1500,
                    expected: 4200,
                },
            ),
            (
                arbeit.id.clone(),
                Activity::Prefetch {
                    folder: FolderId(2),
                    done: 40,
                    total: 300,
                },
            ),
        ]);
        let e = entries(&[privat, arbeit], &status, &activity, &names, 0);
        let texts: Vec<&str> = e.iter().map(|e| e.text.as_str()).collect();
        assert_eq!(
            texts,
            [
                "Privat: Posteingang: 1.500 von 4.200 neuen Mails",
                "Arbeit: Archiv: Inhalte 40 von 300 werden geladen",
            ]
        );
        assert!(e.iter().all(|e| e.busy && !e.problem));
    }

    #[test]
    fn connecting_syncing_waiting_and_problems() {
        let a = account("Privat", 1);
        let id = a.id.clone();
        let one = |s: SyncStatus, act: Option<Activity>| {
            let status = BTreeMap::from([(id.clone(), s)]);
            let activity: BTreeMap<_, _> = act.map(|x| (id.clone(), x)).into_iter().collect();
            entries(std::slice::from_ref(&a), &status, &activity, &names, 0)
        };
        assert_eq!(
            one(SyncStatus::Connecting, None)[0].text,
            "Privat: Verbinde …"
        );
        assert_eq!(
            one(SyncStatus::Syncing, None)[0].text,
            "Privat: Synchronisiere …"
        );
        assert_eq!(
            one(
                SyncStatus::Syncing,
                Some(Activity::Folder {
                    folder: FolderId(9),
                    fetched: 0,
                    expected: 0
                })
            )[0]
            .text,
            "Privat: Ordner wird abgeglichen …"
        );
        assert!(one(SyncStatus::Online(PushMode::Idle), None).is_empty());
        assert!(one(SyncStatus::Online(PushMode::Idle), Some(Activity::Waiting)).is_empty());
        assert_eq!(
            one(
                SyncStatus::Online(PushMode::Poll),
                Some(Activity::Body(FolderId(1)))
            )[0]
            .text,
            "Privat: Posteingang: Mail wird geladen …"
        );
        let offline = one(
            SyncStatus::Offline {
                reason: "x".into(),
                retry_in: Duration::from_secs(5),
            },
            None,
        );
        assert!(offline[0].problem && !offline[0].busy);
    }

    #[test]
    fn outbox_and_idle() {
        let e = entries(&[], &BTreeMap::new(), &BTreeMap::new(), &names, 2);
        assert_eq!(e[0].text, "Postausgang: 2 Mails werden gesendet …");
        assert_eq!(idle_text(Some("15:49")), "Alles aktuell · Stand 15:49");
        assert_eq!(idle_text(None), "Alles aktuell");
        assert_eq!(grouped(0), "0");
        assert_eq!(grouped(999), "999");
        assert_eq!(grouped(1000), "1.000");
        assert_eq!(grouped(1_234_567), "1.234.567");
    }
}
