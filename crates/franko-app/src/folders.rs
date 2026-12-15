//! Ordner eines Kontos für die Ordnerleiste: Rolle, Reihenfolge, Sichtbarkeit (rein, getestet).
//!
//! Reihenfolge: Posteingang, dann die Sonderordner (Entwürfe, Gesendet, Archiv, Spam, Papierkorb),
//! dann alle übrigen alphabetisch; Unterordner folgen direkt ihrem Elternordner. Sichtbar sind
//! abonnierte Ordner und – damit die Hierarchie stimmt – Elternordner abonnierter Ordner.

use std::cmp::Ordering;
use std::collections::HashMap;

use franko_core::mailbox::{decode_mutf7, is_inbox};
use franko_store::Folder;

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
    let by_name: HashMap<&str, &Folder> =
        folders.iter().map(|f| (f.info.name.as_str(), f)).collect();
    let visible = |f: &Folder| {
        f.info.subscribed
            || folders.iter().any(|c| {
                c.info.subscribed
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
