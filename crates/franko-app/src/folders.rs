//! Ordner eines Kontos für die Ordnerleiste: Rolle, Reihenfolge, Sichtbarkeit (rein, getestet).
//!
//! Reihenfolge: Posteingang, dann die Sonderordner (Entwürfe, Gesendet, Archiv, Spam, Papierkorb),
//! dann alle übrigen alphabetisch; Unterordner folgen direkt ihrem Elternordner. Sichtbar sind
//! abonnierte Ordner und – damit die Hierarchie stimmt – Elternordner abonnierter Ordner.
//!
//! Ab M07 sind Sonderordner **Rollen** ([`AccountRoles`]): Der Baum zeigt pro Konto erst die Rollen
//! (Mails aller Quellordner), dann die übrigen Ordner; zugeordnete Ordner nicht noch einmal.

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

use franko_core::i18n::tr;
use franko_core::mailbox::{decode_mutf7, is_inbox};
use franko_core::roles::{self, FolderRef, FolderSettings, Resolved, SpecialRole};
use franko_store::{Folder, FolderId};

/// Rolle eines Ordners (nach Name bzw. RFC 6154).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Role {
    Inbox,
    Drafts,
    Sent,
    Archive,
    Junk,
    Trash,
    All,
    Flagged,
    Other,
}

impl Role {
    /// Rolle mit Quellordnern und Ziel (ohne Posteingang).
    pub fn special(self) -> Option<SpecialRole> {
        match self {
            Role::Drafts => Some(SpecialRole::Drafts),
            Role::Sent => Some(SpecialRole::Sent),
            Role::Archive => Some(SpecialRole::Archive),
            Role::Junk => Some(SpecialRole::Junk),
            Role::Trash => Some(SpecialRole::Trash),
            _ => None,
        }
    }
}

/// Name einer Rolle bzw. gemeinsamen Ansicht, schon übersetzt (nicht noch einmal `tr`).
pub fn role_title(role: Role) -> &'static str {
    tr(match role {
        Role::Inbox => "Posteingang",
        Role::Drafts => "Entwürfe",
        Role::Sent => "Gesendet",
        Role::Archive => "Archiv",
        Role::Junk => "Spam",
        Role::Trash => "Papierkorb",
        Role::All => "Alle Nachrichten",
        Role::Flagged => "Markiert",
        Role::Other => "Ordner",
    })
}

impl From<SpecialRole> for Role {
    fn from(r: SpecialRole) -> Self {
        match r {
            SpecialRole::Drafts => Role::Drafts,
            SpecialRole::Sent => Role::Sent,
            SpecialRole::Archive => Role::Archive,
            SpecialRole::Junk => Role::Junk,
            SpecialRole::Trash => Role::Trash,
        }
    }
}

/// Rolle nach Name bzw. Server-Attribut allein (ohne Zuordnung des Nutzers).
pub fn role(f: &Folder) -> Role {
    if is_inbox(&f.info.name) {
        return Role::Inbox;
    }
    let Some(su) = f.info.special_use.as_deref() else {
        return Role::Other;
    };
    match su.to_ascii_lowercase().as_str() {
        "\\drafts" => Role::Drafts,
        "\\sent" => Role::Sent,
        "\\archive" => Role::Archive,
        "\\junk" => Role::Junk,
        "\\trash" => Role::Trash,
        "\\all" => Role::All,
        "\\flagged" => Role::Flagged,
        _ => Role::Other,
    }
}

/// Sortierschlüssel je Hierarchiestufe: Rolle, dann Name ohne Groß-/Kleinschreibung.
fn key(
    name: &str,
    delimiter: Option<char>,
    by_name: &HashMap<&str, &Folder>,
) -> Vec<(Role, String)> {
    let parts: Vec<&str> = match delimiter {
        Some(d) => name.split(d).collect(),
        None => vec![name],
    };
    let mut out = Vec::with_capacity(parts.len());
    let mut prefix = String::new();
    for (i, part) in parts.iter().enumerate() {
        if i > 0 {
            prefix.extend(delimiter);
        }
        prefix.push_str(part);
        let r = by_name
            .get(prefix.as_str())
            .map_or(Role::Other, |f| role(f));
        out.push((r, sort_name(&decode_mutf7(part))));
    }
    out
}

/// Name zum Sortieren: ohne Groß-/Kleinschreibung, Umlaute wie ihr Grundbuchstabe (DIN 5007-1).
fn sort_name(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    for c in name.to_lowercase().chars() {
        match c {
            'ä' => out.push('a'),
            'ö' => out.push('o'),
            'ü' => out.push('u'),
            'ß' => out.push_str("ss"),
            c => out.push(c),
        }
    }
    out
}

/// Die sichtbaren Ordner in Baumreihenfolge.
pub fn visible_tree(folders: &[Folder]) -> Vec<&Folder> {
    visible_tree_with(folders, |f| f.info.subscribed)
}

/// Wie [`visible_tree`], mit eigener Bedingung statt „abonniert“.
fn visible_tree_with(folders: &[Folder], shown: impl Fn(&Folder) -> bool) -> Vec<&Folder> {
    let by_name: HashMap<&str, &Folder> =
        folders.iter().map(|f| (f.info.name.as_str(), f)).collect();
    let visible = |f: &Folder| {
        shown(f)
            || folders.iter().any(|c| {
                shown(c)
                    && f.info
                        .delimiter
                        .is_some_and(|d| c.info.name.starts_with(&format!("{}{d}", f.info.name)))
            })
    };
    let mut out: Vec<(Vec<(Role, String)>, &Folder)> = folders
        .iter()
        .filter(|f| visible(f))
        .map(|f| (key(&f.info.name, f.info.delimiter, &by_name), f))
        .collect();
    out.sort_by(|a, b| {
        a.0.cmp(&b.0)
            .then_with(|| a.1.info.name.cmp(&b.1.info.name))
    });
    out.into_iter().map(|(_, f)| f).collect()
}

/// Eine Rolle eines Kontos: aufgelöste Zuordnung samt Ordner-IDs.
#[derive(Debug, Clone)]
pub struct RoleEntry {
    pub resolved: Resolved,
    pub sources: Vec<FolderId>,
    pub target: Option<FolderId>,
}

/// Rollen eines Kontos.
#[derive(Debug, Clone, Default)]
pub struct AccountRoles {
    pub inbox: Option<FolderId>,
    /// Die fünf Rollen in fester Reihenfolge.
    pub roles: Vec<RoleEntry>,
    /// Zugeordneter Ordner → Rolle (auch der Posteingang).
    pub of: HashMap<FolderId, Role>,
}

impl AccountRoles {
    pub fn new(folders: &[Folder], settings: &FolderSettings) -> Self {
        let refs: Vec<FolderRef<'_>> = folders
            .iter()
            .map(|f| FolderRef {
                name: &f.info.name,
                delimiter: f.info.delimiter,
                special_use: f.info.special_use.as_deref(),
                selectable: f.info.selectable,
            })
            .collect();
        let id_of = |name: &str| folders.iter().find(|f| f.info.name == name).map(|f| f.id);
        let inbox = folders
            .iter()
            .find(|f| is_inbox(&f.info.name) && f.info.selectable)
            .map(|f| f.id);
        let mut of = HashMap::new();
        of.extend(inbox.map(|id| (id, Role::Inbox)));
        let roles = roles::resolve(&refs, settings)
            .into_iter()
            .map(|resolved| {
                let sources: Vec<FolderId> = resolved.sources().filter_map(id_of).collect();
                for id in &sources {
                    of.insert(*id, resolved.role.into());
                }
                let target = resolved.target.as_deref().and_then(id_of);
                RoleEntry {
                    resolved,
                    sources,
                    target,
                }
            })
            .collect();
        Self { inbox, roles, of }
    }

    pub fn entry(&self, role: SpecialRole) -> Option<&RoleEntry> {
        self.roles.iter().find(|e| e.resolved.role == role)
    }

    /// Quellordner einer Rolle (Posteingang: `INBOX`).
    pub fn sources(&self, role: Role) -> Vec<FolderId> {
        match role {
            Role::Inbox => self.inbox.into_iter().collect(),
            r => r
                .special()
                .and_then(|r| self.entry(r))
                .map(|e| e.sources.clone())
                .unwrap_or_default(),
        }
    }

    /// Standardziel einer Rolle: Wohin „in die Rolle verschieben“ schreibt.
    pub fn target(&self, role: Role) -> Option<FolderId> {
        match role {
            Role::Inbox => self.inbox,
            r => r
                .special()
                .and_then(|r| self.entry(r))
                .and_then(|e| e.target),
        }
    }

    /// Rolle eines Ordners (nicht zugeordnet: `Other`, `\All`/`\Flagged` nach Attribut).
    pub fn role_of(&self, folder: &Folder) -> Role {
        match self.of.get(&folder.id) {
            Some(r) => *r,
            None => match role(folder) {
                r @ (Role::All | Role::Flagged) => r,
                _ => Role::Other,
            },
        }
    }
}

/// Eintrag der Ordnerleiste eines Kontos.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TreeItem<'a> {
    /// Rolle mit ihren Quellordnern.
    Role {
        role: Role,
        sources: Vec<&'a Folder>,
    },
    /// Ein Ordner; `depth` ist die Einrückung.
    Folder { folder: &'a Folder, depth: usize },
}

impl TreeItem<'_> {
    /// Ungelesene: bei Rollen die Summe der Quellen.
    pub fn unseen(&self) -> u32 {
        match self {
            TreeItem::Role { sources, .. } => sources.iter().map(|f| f.unseen).sum(),
            TreeItem::Folder { folder, .. } => folder.unseen,
        }
    }
}

/// Liegt `child` in der Hierarchie unter `parent`?
fn below(child: &Folder, parent: &Folder) -> bool {
    parent.info.delimiter.is_some_and(|d| {
        child
            .info
            .name
            .strip_prefix(parent.info.name.as_str())
            .is_some_and(|rest| rest.starts_with(d))
    })
}

/// Sichtbare Zeile der Ordnerleiste, siehe [`open_tree`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TreeRow<'a> {
    pub item: TreeItem<'a>,
    /// Name, unter dem sich die Zeile auf- und zuklappen lässt; `None` ohne Unterordner.
    pub fold: Option<&'a str>,
    pub collapsed: bool,
    /// Ungelesene; zugeklappt samt der verborgenen Unterordner.
    pub unseen: u32,
}

/// Wie [`account_tree`], ohne die Unterordner zugeklappter Einträge.
pub fn open_tree<'a>(
    folders: &'a [Folder],
    roles: &AccountRoles,
    settings: &FolderSettings,
) -> Vec<TreeRow<'a>> {
    let mut items = account_tree(folders, roles, settings)
        .into_iter()
        .peekable();
    let mut out: Vec<TreeRow<'a>> = Vec::new();
    while let Some(item) = items.next() {
        let own: Vec<&'a Folder> = match &item {
            // Nur mit `hide_assigned` stehen Unterordner unter ihrer Rolle.
            TreeItem::Role { .. } if !settings.hide_assigned => Vec::new(),
            TreeItem::Role { sources, .. } => sources.clone(),
            TreeItem::Folder { folder, .. } => vec![folder],
        };
        let is_child = |i: &TreeItem<'a>| match i {
            TreeItem::Folder { folder, .. } => own.iter().any(|p| below(folder, p)),
            TreeItem::Role { .. } => false,
        };
        let shut = own
            .iter()
            .map(|f| f.info.name.as_str())
            .find(|n| settings.collapsed.contains(*n));
        let parent = items.peek().is_some_and(is_child);
        let fold = parent
            .then(|| shut.or_else(|| own.first().map(|f| f.info.name.as_str())))
            .flatten();
        let collapsed = parent && shut.is_some();
        let mut unseen = item.unseen();
        if collapsed {
            while let Some(hidden) = items.next_if(is_child) {
                unseen += hidden.unseen();
            }
        }
        out.push(TreeRow {
            item,
            fold,
            collapsed,
            unseen,
        });
    }
    out
}

/// Ordnerleiste eines Kontos: Rollen in fester Reihenfolge (nur mit Quellen), darunter Unterordner
/// ihrer Quellordner, dann die übrigen Ordner als Baum. Mit `hide_assigned` erscheinen
/// zugeordnete Ordner nicht noch einmal; `show_all` zeigt auch nicht abonnierte Ordner.
pub fn account_tree<'a>(
    folders: &'a [Folder],
    roles: &AccountRoles,
    settings: &FolderSettings,
) -> Vec<TreeItem<'a>> {
    let by_id: HashMap<FolderId, &Folder> = folders.iter().map(|f| (f.id, f)).collect();
    let tree: Vec<&Folder> = if settings.show_all {
        let mut all: Vec<&Folder> = folders.iter().collect();
        let order: HashMap<FolderId, usize> = visible_tree_with(folders, |_| true)
            .iter()
            .enumerate()
            .map(|(i, f)| (f.id, i))
            .collect();
        all.sort_by_key(|f| order.get(&f.id).copied().unwrap_or(usize::MAX));
        all
    } else {
        visible_tree(folders)
    };
    let assigned = |f: &Folder| roles.of.contains_key(&f.id);
    let mut out = Vec::new();
    let mut placed: HashSet<FolderId> = HashSet::new();
    let role_list: Vec<(Role, Vec<FolderId>)> =
        std::iter::once((Role::Inbox, roles.sources(Role::Inbox)))
            .chain(
                roles
                    .roles
                    .iter()
                    .map(|e| (Role::from(e.resolved.role), e.sources.clone())),
            )
            .collect();
    for (role, ids) in role_list {
        let sources: Vec<&Folder> = ids.iter().filter_map(|id| by_id.get(id).copied()).collect();
        if sources.is_empty() {
            continue;
        }
        out.push(TreeItem::Role {
            role,
            sources: sources.clone(),
        });
        if !settings.hide_assigned {
            continue;
        }
        // Unterordner der Quellen direkt unter der Rolle.
        for f in &tree {
            if placed.contains(&f.id) || assigned(f) {
                continue;
            }
            if let Some(parent) = sources.iter().find(|s| below(f, s)) {
                placed.insert(f.id);
                out.push(TreeItem::Folder {
                    folder: f,
                    depth: f.depth().saturating_sub(parent.depth()),
                });
            }
        }
    }
    for f in tree {
        if placed.contains(&f.id) || (settings.hide_assigned && assigned(f)) {
            continue;
        }
        // Liegt der Elternordner unter einer Rolle, ist der Ordner dort schon eingereiht.
        out.push(TreeItem::Folder {
            folder: f,
            depth: f.depth(),
        });
    }
    out
}

/// Ungelesene im Posteingang (für den Zähler eines Kontos und „Gemeinsam“).
pub fn inbox_unseen(folders: &[Folder]) -> u32 {
    folders
        .iter()
        .filter(|f| role(f) == Role::Inbox)
        .map(|f| f.unseen)
        .sum()
}

/// Zähler wie in der Ordnerleiste: ab 1000 gekürzt.
pub fn counter(n: u32) -> String {
    match n.cmp(&1000) {
        Ordering::Less => n.to_string(),
        _ => format!("{}k", n / 1000),
    }
}

#[cfg(test)]
mod tests {
    use franko_store::{FolderId, FolderInfo, FolderState};

    use super::*;

    fn f(name: &str, special: Option<&str>, subscribed: bool) -> Folder {
        Folder {
            id: FolderId(name.len() as i64),
            info: FolderInfo {
                name: name.into(),
                delimiter: Some('/'),
                attributes: Vec::new(),
                special_use: special.map(Into::into),
                subscribed,
                selectable: true,
            },
            state: FolderState::default(),
            total: 0,
            unseen: 3,
            synced_at: None,
        }
    }

    #[test]
    fn specials_first_children_follow_parents() {
        let folders = vec![
            f("Zeug", None, true),
            f("Archiv/2025", None, true),
            f("Papierkorb", Some("\\Trash"), true),
            f("INBOX", None, true),
            f("Entw&APw-rfe", Some("\\Drafts"), true),
            f("Archiv", Some("\\Archive"), true),
            f("Gesendet", Some("\\Sent"), true),
            f("apfel", None, true),
            f("Ärger", None, true),
            f("INBOX/Rechnungen", None, true),
            f("Alt", None, false),
            f("Projekte/Franko", None, true),
            f("Projekte", None, false),
        ];
        let names: Vec<&str> = visible_tree(&folders)
            .iter()
            .map(|f| f.info.name.as_str())
            .collect();
        assert_eq!(
            names,
            vec![
                "INBOX",
                "INBOX/Rechnungen",
                "Entw&APw-rfe",
                "Gesendet",
                "Archiv",
                "Archiv/2025",
                "Papierkorb",
                "apfel",
                "Ärger",
                "Projekte",
                "Projekte/Franko",
                "Zeug",
            ]
        );
    }

    fn ids(n: i64, mut f: Folder) -> Folder {
        f.id = FolderId(n);
        f
    }

    fn mailbox() -> Vec<Folder> {
        vec![
            ids(1, f("INBOX", None, true)),
            ids(2, f("INBOX/Rechnungen", None, true)),
            ids(3, f("Sent", Some("\\Sent"), true)),
            ids(4, f("Gesendet", None, true)),
            ids(5, f("Archive", Some("\\Archive"), true)),
            ids(6, f("Archive/2025", None, true)),
            ids(7, f("Trash", Some("\\Trash"), true)),
            ids(8, f("Projekte", None, true)),
            ids(9, f("Alt", None, false)),
        ]
    }

    fn labels(items: &[TreeItem<'_>]) -> Vec<String> {
        items
            .iter()
            .map(|i| match i {
                TreeItem::Role { role, sources } => format!(
                    "{role:?}[{}]",
                    sources
                        .iter()
                        .map(|f| f.info.name.as_str())
                        .collect::<Vec<_>>()
                        .join(",")
                ),
                TreeItem::Folder { folder, depth } => {
                    format!("{}{}", "  ".repeat(*depth), folder.info.name)
                }
            })
            .collect()
    }

    /// Kriterium: Ungelesen-Zähler der Rolle = Summe der Quellen. Dazu der Baum: Rollen in fester
    /// Reihenfolge, Unterordner unter der Rolle, zugeordnete Ordner nicht doppelt.
    #[test]
    fn role_tree_and_counter_sum() {
        let folders = mailbox();
        let mut settings = FolderSettings::default();
        let roles = AccountRoles::new(&folders, &settings);
        let sent = roles.entry(SpecialRole::Sent).unwrap().resolved.clone();
        settings.set_source(&sent, "Gesendet", true);
        let roles = AccountRoles::new(&folders, &settings);
        assert_eq!(roles.sources(Role::Sent), [FolderId(3), FolderId(4)]);
        assert_eq!(roles.target(Role::Sent), Some(FolderId(3)));
        assert_eq!(roles.target(Role::Inbox), Some(FolderId(1)));

        let tree = account_tree(&folders, &roles, &settings);
        assert_eq!(
            labels(&tree),
            [
                "Inbox[INBOX]",
                "  INBOX/Rechnungen",
                "Sent[Sent,Gesendet]",
                "Archive[Archive]",
                "  Archive/2025",
                "Trash[Trash]",
                "Projekte",
            ]
        );
        // Jeder Ordner hat 3 Ungelesene.
        let sent_item = tree
            .iter()
            .find(|i| {
                matches!(
                    i,
                    TreeItem::Role {
                        role: Role::Sent,
                        ..
                    }
                )
            })
            .unwrap();
        assert_eq!(sent_item.unseen(), 6);

        // Doppelt zeigen erlaubt; alle Ordner zeigen.
        settings.hide_assigned = false;
        settings.show_all = true;
        let tree = account_tree(&folders, &roles, &settings);
        let names = labels(&tree);
        assert_eq!(
            &names[..4],
            [
                "Inbox[INBOX]",
                "Sent[Sent,Gesendet]",
                "Archive[Archive]",
                "Trash[Trash]"
            ]
        );
        assert!(names.contains(&"Gesendet".to_owned()) && names.contains(&"Alt".to_owned()));
        assert!(
            names.contains(&"  Archive/2025".to_owned())
                || names.contains(&" Archive/2025".to_owned())
                || names.iter().any(|n| n.trim() == "Archive/2025")
        );
    }

    /// Zugeklappt verschwinden alle Ebenen darunter, ihre Ungelesenen zählen beim Elternordner.
    #[test]
    fn collapsed_entries_hide_their_subfolders() {
        let mut folders = mailbox();
        folders.push(ids(10, f("Projekte/Franko", None, true)));
        folders.push(ids(11, f("Projekte/Franko/Presse", None, true)));
        folders.push(ids(12, f("Projekte-Alt", None, true)));
        let mut settings = FolderSettings::default();
        let roles = AccountRoles::new(&folders, &settings);
        let shown = |settings: &FolderSettings| -> Vec<(String, Option<String>, bool, u32)> {
            open_tree(&folders, &roles, settings)
                .into_iter()
                .map(|r| {
                    let label = labels(std::slice::from_ref(&r.item)).remove(0);
                    (label, r.fold.map(str::to_owned), r.collapsed, r.unseen)
                })
                .collect()
        };
        let row = |label: &str, fold: Option<&str>, collapsed, unseen| {
            (label.to_owned(), fold.map(str::to_owned), collapsed, unseen)
        };
        let open = shown(&settings);
        assert_eq!(open.len(), account_tree(&folders, &roles, &settings).len());
        assert!(open.contains(&row("Inbox[INBOX]", Some("INBOX"), false, 3)));
        assert!(open.contains(&row("Trash[Trash]", None, false, 3)));
        assert!(open.contains(&row("  Projekte/Franko", Some("Projekte/Franko"), false, 3)));

        settings.collapsed = ["INBOX", "Projekte", "Gibt es nicht"]
            .map(Into::into)
            .into();
        let shut = shown(&settings);
        assert!(shut.contains(&row("Inbox[INBOX]", Some("INBOX"), true, 6)));
        assert!(shut.contains(&row("Projekte", Some("Projekte"), true, 9)));
        assert!(shut.contains(&row("Projekte-Alt", None, false, 3)));
        assert!(
            !shut
                .iter()
                .any(|r| r.0.contains('/') && r.0.trim() != "Archive/2025")
        );

        // Zugeordnete Ordner doppelt zeigen: Unterordner stehen unter dem Ordner, nicht der Rolle.
        settings.hide_assigned = false;
        let double = shown(&settings);
        assert!(double.contains(&row("Inbox[INBOX]", None, false, 3)));
        assert!(double.contains(&row("INBOX", Some("INBOX"), true, 6)));
    }

    #[test]
    fn roles_and_counters() {
        assert_eq!(role(&f("inbox", None, true)), Role::Inbox);
        assert_eq!(role(&f("Spam", Some("\\Junk"), true)), Role::Junk);
        assert_eq!(role(&f("X", Some("\\Unbekannt"), true)), Role::Other);
        assert_eq!(
            inbox_unseen(&[f("INBOX", None, true), f("A", None, true)]),
            3
        );
        assert_eq!(counter(999), "999");
        assert_eq!(counter(12_345), "12k");
    }
}
