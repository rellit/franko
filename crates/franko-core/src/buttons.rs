//! Eigene Verschiebe-Knöpfe der Aktionsleiste (M08): Bezeichnung, Icon, Ziel (Rolle oder
//! bestimmter Ordner eines Kontos), Verschieben oder Kopieren, optional als gelesen markieren.
//! Gespeichert als `[[toolbar.buttons]]`; die Reihenfolge bestimmt Alt+1 … Alt+9.

use serde::{Deserialize, Serialize};

use crate::account::AccountId;
use crate::roles::SpecialRole;

/// Ziel eines Knopfs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "art", rename_all = "kebab-case")]
pub enum ButtonTarget {
    /// Standardziel der Rolle im Konto der jeweiligen Mail.
    Role { role: SpecialRole },
    /// Posteingang des Kontos der jeweiligen Mail.
    Inbox,
    /// Ein bestimmter Ordner: wirkt nur auf Mails dieses Kontos.
    Folder { account: AccountId, folder: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct MoveButton {
    pub label: String,
    /// Name aus der Icon-Auswahl (z. B. `folder`).
    pub icon: String,
    pub target: ButtonTarget,
    /// Kopieren statt verschieben.
    pub copy: bool,
    /// Zusätzlich als gelesen markieren.
    pub mark_read: bool,
    /// Bezeichnung neben dem Icon zeigen.
    pub show_label: bool,
    /// Ausgeblendet (Auge-Symbol), bleibt aber gespeichert.
    pub hidden: bool,
}

impl Default for MoveButton {
    fn default() -> Self {
        Self {
            // Vorschlag für einen neuen Knopf, danach Daten des Nutzers.
            label: crate::i18n::tr("Später").into(),
            icon: "folder".into(),
            target: ButtonTarget::Inbox,
            copy: false,
            mark_read: false,
            show_label: false,
            hidden: false,
        }
    }
}

/// `[toolbar]` in `settings.toml`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct Toolbar {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub buttons: Vec<MoveButton>,
}

impl Toolbar {
    /// Sichtbare Knöpfe mit ihrem Index in `buttons`, in Leistenreihenfolge (Alt+1 … Alt+9).
    pub fn visible(&self) -> impl Iterator<Item = (usize, &MoveButton)> {
        self.buttons.iter().enumerate().filter(|(_, b)| !b.hidden)
    }
}
