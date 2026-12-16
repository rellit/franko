//! Aktionen, die die Oberfläche sofort im Cache ausführt und die die Sync-Engine danach am Server
//! nachholt (Offline-Warteschlange). M03 legt Schema und Ablauf fest; die übrigen Aktionen
//! (Verschieben, Löschen, Spam …) kommen in M08.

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
}

impl Action {
    /// Kurzname fürs Protokoll (ohne Inhalte).
    pub fn label(&self) -> &'static str {
        match self {
            Action::SetFlags { .. } => "flags",
            Action::SetSpecialUse { .. } => "special-use",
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
}
