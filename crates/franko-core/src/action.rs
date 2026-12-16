//! Aktionen, die die Oberfläche sofort im Cache ausführt und die die Sync-Engine danach am Server
//! nachholt (Offline-Warteschlange): Flags (M03), Sonderordner (M07), Verschieben, Kopieren,
//! Löschen und Ordner-Aktionen (M08).

use serde::{Deserialize, Serialize};

/// Eine Aktion an genau einer Mail, adressiert über Ordnername, UIDVALIDITY und UID. Stimmt die
/// UIDVALIDITY nicht mehr oder ist die Mail am Server weg, wird die Aktion verworfen. Dazu
/// Aktionen an Ordnern (Sonderordner am Server markieren).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "art", rename_all = "kebab-case")]
pub enum Action {
    /// Flags setzen und entfernen, z. B. `\Seen` für „gelesen“.
    SetFlags {
        folder: String,
        uidvalidity: u32,
        uid: u32,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        add: Vec<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        remove: Vec<String>,
    },
    /// Ordner am Server als Sonderordner kennzeichnen (RFC 6154 über `/private/specialuse`,
    /// RFC 5464). Nur nach ausdrücklicher Zustimmung des Nutzers (M07).
    SetSpecialUse {
        folder: String,
        /// Attribut, z. B. `\Sent`.
        attribute: String,
    },
    /// Mail in einen anderen Ordner desselben Kontos verschieben (`UID MOVE`, sonst `UID COPY` +
    /// `\Deleted` + `UID EXPUNGE`). Flags werden vorher gesetzt, damit sie mitwandern (Spam:
    /// `$Junk`). Der Cache zeigt die Mail bis dahin schon im Ziel (M08).
    Move {
        folder: String,
        uidvalidity: u32,
        uid: u32,
        target: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        add: Vec<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        remove: Vec<String>,
    },
    /// Mail in einen anderen Ordner desselben Kontos kopieren (`UID COPY`).
    Copy {
        folder: String,
        uidvalidity: u32,
        uid: u32,
        target: String,
    },
    /// Mail endgültig löschen: `\Deleted` und `UID EXPUNGE` (ohne UIDPLUS bleibt sie als gelöscht
    /// markiert, damit kein anderes Programm Mails verliert).
    Expunge {
        folder: String,
        uidvalidity: u32,
        uid: u32,
    },
    /// Eine Mail aus dem Cache (Inhalts-Datei) in einen Ordner hochladen – Verschieben zwischen
    /// Konten, später Gesendet und Entwürfe.
    Append {
        folder: String,
        /// Schlüssel der Inhalts-Datei im Cache.
        blob: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        flags: Vec<String>,
        /// Eingangsdatum (Unix-Sekunden), bleibt beim Hochladen erhalten.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        internal_date: Option<i64>,
    },
    /// Älteren Entwurf löschen (M10): die Mail mit dieser Message-ID (ohne spitze Klammern) im
    /// Ordner. Über die Message-ID, weil die UID beim Hochladen oft noch unbekannt ist.
    RemoveDraft { folder: String, message_id: String },
    /// Alle Mails eines Ordners als gelesen markieren.
    MarkAllSeen { folder: String, uidvalidity: u32 },
    /// Ordner leeren (Spam, Papierkorb): alle Mails endgültig löschen.
    Empty { folder: String, uidvalidity: u32 },
    /// Ordner anlegen (und abonnieren).
    CreateFolder { name: String },
    /// Ordner umbenennen bzw. umhängen.
    RenameFolder { from: String, to: String },
    /// Ordner mit allen Mails löschen.
    DeleteFolder { name: String },
    /// Ordner abonnieren bzw. abbestellen.
    Subscribe { name: String, on: bool },
}

impl Action {
    /// Kurzname fürs Protokoll (ohne Inhalte).
    pub fn label(&self) -> &'static str {
        match self {
            Action::SetFlags { .. } => "flags",
            Action::SetSpecialUse { .. } => "special-use",
            Action::Move { .. } => "move",
            Action::Copy { .. } => "copy",
            Action::Expunge { .. } => "expunge",
            Action::Append { .. } => "append",
            Action::RemoveDraft { .. } => "remove-draft",
            Action::MarkAllSeen { .. } => "mark-all-seen",
            Action::Empty { .. } => "empty",
            Action::CreateFolder { .. } => "create-folder",
            Action::RenameFolder { .. } => "rename-folder",
            Action::DeleteFolder { .. } => "delete-folder",
            Action::Subscribe { .. } => "subscribe",
        }
    }

    /// Ändert die Aktion die Ordnerliste (danach neu holen)?
    pub fn changes_folder_list(&self) -> bool {
        matches!(
            self,
            Action::SetSpecialUse { .. }
                | Action::CreateFolder { .. }
                | Action::RenameFolder { .. }
                | Action::DeleteFolder { .. }
                | Action::Subscribe { .. }
        )
    }

    /// Ordner, deren Inhalt sich durch die Aktion ändert (danach abgleichen).
    pub fn touched_folders(&self) -> Vec<&str> {
        match self {
            Action::Move { folder, target, .. } => vec![folder, target],
            Action::Copy { target, .. } => vec![target],
            Action::Expunge { folder, .. }
            | Action::MarkAllSeen { folder, .. }
            | Action::Empty { folder, .. }
            | Action::Append { folder, .. }
            | Action::RemoveDraft { folder, .. } => vec![folder],
            _ => Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn roundtrip_as_json_like_toml() {
        let a = Action::SetFlags {
            folder: "INBOX".into(),
            uidvalidity: 7,
            uid: 42,
            add: vec!["\\Seen".into()],
            remove: vec![],
        };
        let text = toml::to_string(&a).unwrap();
        assert!(text.contains("art = \"set-flags\""), "{text}");
        assert_eq!(toml::from_str::<Action>(&text).unwrap(), a);
    }

    #[test]
    fn move_roundtrip_and_touched_folders() {
        let a = Action::Move {
            folder: "INBOX".into(),
            uidvalidity: 7,
            uid: 3,
            target: "Junk".into(),
            add: vec!["$Junk".into()],
            remove: vec!["$NotJunk".into()],
        };
        let text = toml::to_string(&a).unwrap();
        assert!(text.contains("art = \"move\""), "{text}");
        assert_eq!(toml::from_str::<Action>(&text).unwrap(), a);
        assert_eq!(a.touched_folders(), ["INBOX", "Junk"]);
        assert!(!a.changes_folder_list());
        assert!(Action::CreateFolder { name: "X".into() }.changes_folder_list());
    }
}
