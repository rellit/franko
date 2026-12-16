//! Aktionen auf eine Auswahl (M08), reine Logik: wohin jede Mail geht (je nach ihrem Konto), was
//! die Umkehrung ist, was in der Hinweisleiste steht und wann vorher gefragt wird.
//!
//! Gelesen, Markieren und Spam-Keywords sind Flag-Änderungen „an Ort und Stelle“
//! ([`Op::Move`] mit dem jetzigen Ordner als Ziel); so landen sie auch bei einer Mail, die gerade
//! noch verschoben wird, beim richtigen Eintrag der Warteschlange.

use std::collections::{HashMap, HashSet};

use franko_core::account::AccountId;
use franko_core::i18n::{number, tr, trf};
use franko_store::FolderId;

use crate::folders::{AccountRoles, Role, role_title};

pub const SEEN: &str = "\\Seen";
pub const FLAGGED: &str = "\\Flagged";
pub const JUNK: &str = "$Junk";
pub const NOT_JUNK: &str = "$NotJunk";

/// Was mit der Auswahl geschehen soll.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verb {
    Archive,
    Spam,
    NotSpam,
    /// In den Papierkorb; im Papierkorb (oder ohne einen) endgültig, nach Rückfrage.
    Delete,
    DeleteForever,
    /// Alle gelesen, wenn eine ungelesen ist, sonst alle ungelesen.
    ToggleSeen,
    ToggleFlag,
    /// Ins Standardziel einer Rolle im Konto der jeweiligen Mail.
    ToRole {
        role: Role,
        copy: bool,
        mark_read: bool,
    },
    /// In einen bestimmten Ordner. Mails anderer Konten gehen nur per Drag & Drop mit
    /// (`across`), nach Rückfrage.
    ToFolder {
        folder: FolderId,
        copy: bool,
        mark_read: bool,
        across: bool,
    },
}

/// Eine ausgewählte Mail.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picked {
    pub id: i64,
    pub account: AccountId,
    /// Ordner, in dem sie gerade erscheint.
    pub folder: FolderId,
    pub flags: Vec<String>,
}

impl Picked {
    fn has(&self, flag: &str) -> bool {
        self.flags.iter().any(|f| f.eq_ignore_ascii_case(flag))
    }
}

/// Ein Schritt für den Cache bzw. die Warteschlange.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Op {
    /// Verschieben in `target` (= jetziger Ordner: nur Flags ändern).
    Move {
        account: AccountId,
        id: i64,
        target: FolderId,
        add: Vec<String>,
        remove: Vec<String>,
    },
    Copy {
        account: AccountId,
        id: i64,
        target: FolderId,
    },
    /// Endgültig löschen.
    Expunge { account: AccountId, id: i64 },
    /// In ein anderes Konto übertragen (Inhalt anhängen); danach landet das Original im
    /// Papierkorb seines Kontos, wenn `trash` gesetzt ist.
    Transfer {
        account: AccountId,
        id: i64,
        to: AccountId,
        target: FolderId,
        flags: Vec<String>,
        trash: Option<FolderId>,
    },
}

impl Op {
    pub fn account(&self) -> &AccountId {
        match self {
            Op::Move { account, .. }
            | Op::Copy { account, .. }
            | Op::Expunge { account, .. }
            | Op::Transfer { account, .. } => account,
        }
    }

    pub fn id(&self) -> i64 {
        match self {
            Op::Move { id, .. }
            | Op::Copy { id, .. }
            | Op::Expunge { id, .. }
            | Op::Transfer { id, .. } => *id,
        }
    }

    /// Verschwindet die Mail damit aus ihrer Ansicht?
    pub fn removes(&self, from: FolderId) -> bool {
        match self {
            Op::Move { target, .. } => *target != from,
            Op::Copy { .. } => false,
            Op::Expunge { .. } => true,
            Op::Transfer { trash, .. } => trash.is_some(),
        }
    }
}

/// Ergebnis der Planung.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Plan {
    pub ops: Vec<Op>,
    /// Umkehrungen (leer: nicht rückgängig zu machen).
    pub undo: Vec<Op>,
    /// Text der Hinweisleiste.
    pub text: String,
    /// Rückfrage vor dem Ausführen (endgültig löschen, zwischen Konten verschieben).
    pub confirm: Option<String>,
}

/// Was der Planer über Ordner wissen muss.
pub struct Folders<'a> {
    pub roles: &'a HashMap<AccountId, AccountRoles>,
    /// Konto und Anzeigename eines Ordners.
    pub info: &'a dyn Fn(FolderId) -> Option<(AccountId, String)>,
}

impl Folders<'_> {
    fn target(&self, account: &AccountId, role: Role) -> Option<FolderId> {
        self.roles.get(account)?.target(role)
    }

    fn in_role(&self, m: &Picked, role: Role) -> bool {
        self.roles.get(&m.account).is_some_and(|r| {
            r.sources(role).contains(&m.folder) || r.target(role) == Some(m.folder)
        })
    }
}

/// Was sich an den Flags einer Mail tatsächlich ändert (schon gesetzte bleiben außen vor, damit
/// die Umkehrung nichts entfernt, was vorher da war).
fn flag_change(m: &Picked, add: &[&str], remove: &[&str]) -> (Vec<String>, Vec<String>) {
    (
        add.iter()
            .filter(|f| !m.has(f))
            .map(|f| (*f).to_owned())
            .collect(),
        remove
            .iter()
            .filter(|f| m.has(f))
            .map(|f| (*f).to_owned())
            .collect(),
    )
}

/// Verschieben (oder nur Flags) einer Mail samt Umkehrung.
fn move_with_undo(plan: &mut Plan, m: &Picked, target: FolderId, add: &[&str], remove: &[&str]) {
    let (add, remove) = flag_change(m, add, remove);
    if target == m.folder && add.is_empty() && remove.is_empty() {
        return;
    }
    plan.undo.push(Op::Move {
        account: m.account.clone(),
        id: m.id,
        target: m.folder,
        add: remove.clone(),
        remove: add.clone(),
    });
    plan.ops.push(Op::Move {
        account: m.account.clone(),
        id: m.id,
        target,
        add,
        remove,
    });
}

/// Zahl der Mails, die ein Plan anfasst.
fn touched(ops: &[Op]) -> usize {
    ops.iter().map(Op::id).collect::<HashSet<_>>().len()
}

/// Rückfrage vor dem endgültigen Löschen.
const CONFIRM_FOREVER: &str = "{count} endgültig löschen? Das lässt sich nicht rückgängig machen.";

/// „1 Nachricht“, „3 Nachrichten“ (Hinweisleiste, Rückfragen, Mehrfachauswahl).
pub fn message_count(n: usize) -> String {
    if n == 1 {
        tr("1 Nachricht").to_owned()
    } else {
        trf("{n} Nachrichten", &[("n", &number(n as u64))])
    }
}

/// Plant `verb` für die Auswahl.
pub fn plan(verb: &Verb, picked: &[Picked], folders: &Folders<'_>) -> Plan {
    let mut plan = Plan::default();
    match verb {
        Verb::ToggleSeen => {
            let seen = !picked.iter().all(|m| m.has(SEEN));
            for m in picked {
                if seen {
                    move_with_undo(&mut plan, m, m.folder, &[SEEN], &[]);
                } else {
                    move_with_undo(&mut plan, m, m.folder, &[], &[SEEN]);
                }
            }
            let n = message_count(touched(&plan.ops));
            plan.text = if seen {
                trf("{count} als gelesen markiert", &[("count", &n)])
            } else {
                trf("{count} als ungelesen markiert", &[("count", &n)])
            };
        }
        Verb::ToggleFlag => {
            let flag = !picked.iter().all(|m| m.has(FLAGGED));
            for m in picked {
                if flag {
                    move_with_undo(&mut plan, m, m.folder, &[FLAGGED], &[]);
                } else {
                    move_with_undo(&mut plan, m, m.folder, &[], &[FLAGGED]);
                }
            }
            let n = message_count(touched(&plan.ops));
            plan.text = if flag {
                trf("{count} markiert", &[("count", &n)])
            } else {
                trf("Markierung von {count} entfernt", &[("count", &n)])
            };
        }
        Verb::Archive => {
            plan = plan_role(picked, folders, Role::Archive, false, false);
        }
        Verb::Spam => {
            for m in picked {
                if folders.in_role(m, Role::Junk) {
                    continue;
                }
                if let Some(target) = folders.target(&m.account, Role::Junk) {
                    move_with_undo(&mut plan, m, target, &[JUNK], &[NOT_JUNK]);
                }
            }
            plan.text = moved_text(&plan.ops, Role::Junk, picked.len());
        }
        Verb::NotSpam => {
            for m in picked {
                let target = if folders.in_role(m, Role::Junk) {
                    folders.target(&m.account, Role::Inbox).unwrap_or(m.folder)
                } else {
                    m.folder
                };
                move_with_undo(&mut plan, m, target, &[NOT_JUNK], &[JUNK]);
            }
            let n = message_count(touched(&plan.ops));
            plan.text = trf(
                "{count} als „Kein Spam“ in den Posteingang",
                &[("count", &n)],
            );
        }
        Verb::Delete => {
            let mut forever = Vec::new();
            for m in picked {
                match folders.target(&m.account, Role::Trash) {
                    Some(trash) if !folders.in_role(m, Role::Trash) => {
                        move_with_undo(&mut plan, m, trash, &[], &[]);
                    }
                    _ => forever.push(m),
                }
            }
            plan.text = moved_text(&plan.ops, Role::Trash, picked.len());
            if !forever.is_empty() {
                plan.confirm = Some(trf(
                    CONFIRM_FOREVER,
                    &[("count", &message_count(forever.len()))],
                ));
                plan.undo.clear();
                for m in forever {
                    plan.ops.push(Op::Expunge {
                        account: m.account.clone(),
                        id: m.id,
                    });
                }
                plan.text = trf(
                    "{count} gelöscht",
                    &[("count", &message_count(touched(&plan.ops)))],
                );
            }
        }
        Verb::DeleteForever => {
            for m in picked {
                plan.ops.push(Op::Expunge {
                    account: m.account.clone(),
                    id: m.id,
                });
            }
            if !plan.ops.is_empty() {
                plan.confirm = Some(trf(
                    CONFIRM_FOREVER,
                    &[("count", &message_count(plan.ops.len()))],
                ));
            }
            plan.text = trf(
                "{count} endgültig gelöscht",
                &[("count", &message_count(plan.ops.len()))],
            );
        }
        Verb::ToRole {
            role,
            copy,
            mark_read,
        } => {
            plan = plan_role(picked, folders, *role, *copy, *mark_read);
        }
        Verb::ToFolder {
            folder,
            copy,
            mark_read,
            across,
        } => {
            let Some((owner, name)) = (folders.info)(*folder) else {
                return plan;
            };
            let read: &[&str] = if *mark_read { &[SEEN] } else { &[] };
            let mut foreign = 0;
            for m in picked {
                if m.account == owner {
                    if *copy {
                        move_with_undo(&mut plan, m, m.folder, read, &[]);
                        if m.folder != *folder {
                            plan.ops.push(Op::Copy {
                                account: m.account.clone(),
                                id: m.id,
                                target: *folder,
                            });
                        }
                    } else if m.folder != *folder {
                        move_with_undo(&mut plan, m, *folder, read, &[]);
                    }
                } else if *across {
                    foreign += 1;
                    let mut flags: Vec<String> = m
                        .flags
                        .iter()
                        .filter(|f| !f.eq_ignore_ascii_case("\\Deleted"))
                        .cloned()
                        .collect();
                    if *mark_read && !m.has(SEEN) {
                        flags.push(SEEN.to_owned());
                    }
                    plan.ops.push(Op::Transfer {
                        account: m.account.clone(),
                        id: m.id,
                        to: owner.clone(),
                        target: *folder,
                        flags,
                        trash: if *copy {
                            None
                        } else {
                            folders.target(&m.account, Role::Trash)
                        },
                    });
                }
            }
            let n = message_count(touched(&plan.ops));
            plan.text = if *copy {
                plan.undo.clear();
                trf(
                    "{count} nach {folder} kopiert",
                    &[("count", &n), ("folder", &name)],
                )
            } else {
                trf(
                    "{count} nach {folder} verschoben",
                    &[("count", &n), ("folder", &name)],
                )
            };
            if foreign > 0 && !*copy {
                plan.undo.clear();
                plan.confirm = Some(trf(
                    "{count} in ein anderes Konto verschieben? Die Originale kommen dort in den \
                     Papierkorb.",
                    &[("count", &message_count(foreign))],
                ));
            }
        }
    }
    plan
}

/// Ins Standardziel einer Rolle, je Konto.
fn plan_role(
    picked: &[Picked],
    folders: &Folders<'_>,
    role: Role,
    copy: bool,
    mark_read: bool,
) -> Plan {
    let mut plan = Plan::default();
    let read: &[&str] = if mark_read { &[SEEN] } else { &[] };
    for m in picked {
        let Some(target) = folders.target(&m.account, role) else {
            continue;
        };
        if copy {
            move_with_undo(&mut plan, m, m.folder, read, &[]);
            if !folders.in_role(m, role) {
                plan.ops.push(Op::Copy {
                    account: m.account.clone(),
                    id: m.id,
                    target,
                });
            }
        } else if folders.in_role(m, role) {
            // Schon dort (eine der Quellen): höchstens gelesen markieren.
            move_with_undo(&mut plan, m, m.folder, read, &[]);
        } else {
            move_with_undo(&mut plan, m, target, read, &[]);
        }
    }
    if copy {
        plan.undo.clear();
        plan.text = trf(
            "{count} nach {folder} kopiert",
            &[
                ("count", &message_count(touched(&plan.ops))),
                ("folder", &role_title(role)),
            ],
        );
    } else {
        plan.text = moved_text(&plan.ops, role, picked.len());
    }
    plan
}

fn moved_text(ops: &[Op], role: Role, picked: usize) -> String {
    let n = touched(ops);
    if n == 0 && picked > 0 {
        return trf(
            "Kein Ordner für {folder} – nichts verschoben",
            &[("folder", &role_title(role))],
        );
    }
    trf(
        "{count} nach {folder} verschoben",
        &[("count", &message_count(n)), ("folder", &role_title(role))],
    )
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use franko_core::roles::FolderSettings;
    use franko_store::{Folder, FolderInfo};

    use super::*;

    fn folder(id: i64, name: &str, special: Option<&str>) -> Folder {
        Folder {
            id: FolderId(id),
            info: FolderInfo {
                name: name.into(),
                delimiter: Some('/'),
                special_use: special.map(str::to_owned),
                selectable: true,
                subscribed: true,
                ..FolderInfo::default()
            },
            state: franko_store::FolderState::default(),
            total: 0,
            unseen: 0,
            synced_at: None,
        }
    }

    /// Konto A: INBOX 1, Archiv 2, Spam 3, Papierkorb 4, Projekte 5. Konto B: INBOX 11, Junk 13,
    /// ohne Archiv und Papierkorb.
    fn setup() -> (AccountId, AccountId, HashMap<AccountId, AccountRoles>) {
        let a = AccountId::from_random([1; 8]);
        let b = AccountId::from_random([2; 8]);
        let fa = [
            folder(1, "INBOX", None),
            folder(2, "Archiv", Some("\\Archive")),
            folder(3, "Spam", Some("\\Junk")),
            folder(4, "Papierkorb", Some("\\Trash")),
            folder(5, "Projekte", None),
        ];
        let fb = [
            folder(11, "INBOX", None),
            folder(13, "Junk", Some("\\Junk")),
        ];
        let mut roles = HashMap::new();
        roles.insert(
            a.clone(),
            AccountRoles::new(&fa, &FolderSettings::default()),
        );
        roles.insert(
            b.clone(),
            AccountRoles::new(&fb, &FolderSettings::default()),
        );
        (a, b, roles)
    }

    fn info(a: &AccountId, b: &AccountId) -> impl Fn(FolderId) -> Option<(AccountId, String)> {
        let (a, b) = (a.clone(), b.clone());
        move |id: FolderId| match id.0 {
            5 => Some((a.clone(), "Projekte".into())),
            1..=4 => Some((a.clone(), "A".into())),
            _ => Some((b.clone(), "B".into())),
        }
    }

    fn mail(id: i64, account: &AccountId, folder: i64, flags: &[&str]) -> Picked {
        Picked {
            id,
            account: account.clone(),
            folder: FolderId(folder),
            flags: flags.iter().map(|s| (*s).to_owned()).collect(),
        }
    }

    fn targets(plan: &Plan) -> Vec<(i64, i64)> {
        plan.ops
            .iter()
            .filter_map(|op| match op {
                Op::Move { id, target, .. } => Some((*id, target.0)),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn spam_goes_to_each_accounts_junk_with_keywords_and_undo() {
        let (a, b, roles) = setup();
        let info = info(&a, &b);
        let f = Folders {
            roles: &roles,
            info: &info,
        };
        let picked = [
            mail(100, &a, 1, &["$NotJunk"]),
            mail(200, &b, 11, &[]),
            mail(300, &a, 3, &[]),
        ];
        let p = plan(&Verb::Spam, &picked, &f);
        assert_eq!(targets(&p), [(100, 3), (200, 13)], "schon im Spam: bleibt");
        assert_eq!(
            p.ops[0],
            Op::Move {
                account: a.clone(),
                id: 100,
                target: FolderId(3),
                add: vec![JUNK.into()],
                remove: vec![NOT_JUNK.into()],
            }
        );
        assert_eq!(
            p.undo[0],
            Op::Move {
                account: a.clone(),
                id: 100,
                target: FolderId(1),
                add: vec![NOT_JUNK.into()],
                remove: vec![JUNK.into()],
            }
        );
        assert_eq!(p.text, "2 Nachrichten nach Spam verschoben");
        assert!(p.confirm.is_none());

        // Kein Spam: aus dem Spam zurück in den Posteingang.
        let p = plan(&Verb::NotSpam, &[mail(300, &a, 3, &[JUNK])], &f);
        assert_eq!(targets(&p), [(300, 1)]);
    }

    #[test]
    fn delete_moves_to_trash_or_asks_before_deleting_forever() {
        let (a, b, roles) = setup();
        let info = info(&a, &b);
        let f = Folders {
            roles: &roles,
            info: &info,
        };
        let p = plan(
            &Verb::Delete,
            &[mail(1, &a, 1, &[]), mail(2, &a, 2, &[])],
            &f,
        );
        assert_eq!(targets(&p), [(1, 4), (2, 4)]);
        assert_eq!(p.undo.len(), 2);
        assert_eq!(p.text, "2 Nachrichten nach Papierkorb verschoben");
        assert!(p.confirm.is_none());

        // Im Papierkorb bzw. ohne Papierkorb (Konto B): endgültig, mit Rückfrage, ohne Umkehrung.
        let p = plan(
            &Verb::Delete,
            &[mail(1, &a, 4, &[]), mail(2, &b, 11, &[])],
            &f,
        );
        assert_eq!(p.ops.len(), 2);
        assert!(p.ops.iter().all(|o| matches!(o, Op::Expunge { .. })));
        assert!(p.undo.is_empty());
        assert!(
            p.confirm
                .unwrap()
                .starts_with("2 Nachrichten endgültig löschen?")
        );

        let p = plan(&Verb::DeleteForever, &[mail(1, &a, 1, &[])], &f);
        assert!(
            p.confirm
                .unwrap()
                .starts_with("1 Nachricht endgültig löschen?")
        );
    }

    #[test]
    fn toggles_follow_the_whole_selection() {
        let (a, b, roles) = setup();
        let info = info(&a, &b);
        let f = Folders {
            roles: &roles,
            info: &info,
        };
        let some = [mail(1, &a, 1, &[SEEN]), mail(2, &a, 1, &[])];
        let p = plan(&Verb::ToggleSeen, &some, &f);
        assert_eq!(p.ops.len(), 1, "nur die ungelesene");
        assert_eq!(p.text, "1 Nachricht als gelesen markiert");
        let all = [mail(1, &a, 1, &[SEEN]), mail(2, &a, 1, &[SEEN])];
        let p = plan(&Verb::ToggleSeen, &all, &f);
        assert_eq!(p.text, "2 Nachrichten als ungelesen markiert");
        let p = plan(&Verb::ToggleFlag, &all, &f);
        assert_eq!(p.text, "2 Nachrichten markiert");
        assert!(matches!(&p.undo[0], Op::Move { remove, .. } if remove == &[FLAGGED]));
    }

    #[test]
    fn role_button_works_across_accounts_folder_button_only_in_its_own() {
        let (a, b, roles) = setup();
        let info = info(&a, &b);
        let f = Folders {
            roles: &roles,
            info: &info,
        };
        let picked = [mail(1, &a, 1, &[]), mail(2, &b, 11, &[])];
        let p = plan(
            &Verb::ToRole {
                role: Role::Junk,
                copy: false,
                mark_read: true,
            },
            &picked,
            &f,
        );
        assert_eq!(targets(&p), [(1, 3), (2, 13)]);
        assert!(matches!(&p.ops[0], Op::Move { add, .. } if add == &[SEEN]));

        // Archiv gibt es nur in Konto A.
        let p = plan(&Verb::Archive, &picked, &f);
        assert_eq!(targets(&p), [(1, 2)]);
        assert_eq!(p.text, "1 Nachricht nach Archiv verschoben");
        let p = plan(&Verb::Archive, &[mail(2, &b, 11, &[])], &f);
        assert!(p.ops.is_empty());
        assert_eq!(p.text, "Kein Ordner für Archiv – nichts verschoben");

        let to_projekte = |copy, across| Verb::ToFolder {
            folder: FolderId(5),
            copy,
            mark_read: false,
            across,
        };
        let p = plan(&to_projekte(false, false), &picked, &f);
        assert_eq!(targets(&p), [(1, 5)], "Mail aus Konto B bleibt");
        assert_eq!(p.text, "1 Nachricht nach Projekte verschoben");
        let p = plan(&to_projekte(true, false), &picked, &f);
        assert_eq!(
            p.ops,
            [Op::Copy {
                account: a.clone(),
                id: 1,
                target: FolderId(5)
            }]
        );
        assert!(p.undo.is_empty());

        // Per Drag & Drop zwischen Konten: übertragen, Original in den Papierkorb, Rückfrage.
        let p = plan(&to_projekte(false, true), &[mail(2, &b, 11, &[SEEN])], &f);
        assert_eq!(
            p.ops,
            [Op::Transfer {
                account: b.clone(),
                id: 2,
                to: a.clone(),
                target: FolderId(5),
                flags: vec![SEEN.into()],
                trash: None,
            }]
        );
        assert!(p.confirm.is_some());
        assert!(p.undo.is_empty());
    }
}
