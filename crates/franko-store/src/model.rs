//! Datensätze des Caches. Texte aus Kopfzeilen bleiben roh (RFC 2047 kodiert), dekodiert wird beim
//! Anzeigen (M04).

use serde::{Deserialize, Serialize};

/// Datenbank-ID eines Ordners.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct FolderId(pub i64);

/// Ein Ordner, wie ihn LIST meldet.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FolderInfo {
    /// Name am Server (modifiziertes UTF-7).
    pub name: String,
    pub delimiter: Option<char>,
    /// Attribute ohne Sonderordner-Rolle, z. B. `\HasNoChildren`.
    pub attributes: Vec<String>,
    /// Sonderordner-Attribut nach RFC 6154, z. B. `\Sent`.
    pub special_use: Option<String>,
    pub subscribed: bool,
    pub selectable: bool,
}

impl FolderInfo {
    /// Sammelansicht von Gmail („Alle Nachrichten“, „Markiert“, „Wichtig“)? Sie zeigt Mails, die
    /// schon in anderen Ordnern liegen.
    pub fn gmail_view(&self) -> bool {
        let top = self
            .delimiter
            .and_then(|d| self.name.split_once(d))
            .map(|(top, _)| top);
        matches!(top, Some("[Gmail]" | "[Google Mail]"))
            && (matches!(self.special_use.as_deref(), Some("\\All" | "\\Flagged"))
                || self
                    .attributes
                    .iter()
                    .any(|a| a.eq_ignore_ascii_case("\\Important")))
    }

    /// Gleicht Franko den Ordner von selbst ab? Abonnierte Ordner und Sonderordner (auch ohne
    /// Abo: die Rollen zeigen sie immer). Alles andere erst, wenn der Nutzer es öffnet.
    pub fn auto_sync(&self) -> bool {
        let special = self
            .special_use
            .as_deref()
            .and_then(franko_core::roles::SpecialRole::from_attribute)
            .is_some();
        self.selectable && (self.subscribed || special) && !self.gmail_view()
    }
}

/// Abgleichstand eines Ordners.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct FolderState {
    pub uidvalidity: Option<u32>,
    pub uidnext: Option<u32>,
    /// 0 bzw. `None`: Server ohne CONDSTORE oder noch nie abgeglichen.
    pub highestmodseq: Option<u64>,
}

/// Ein Ordner mit Zählern, wie ihn die Oberfläche braucht.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Folder {
    pub id: FolderId,
    pub info: FolderInfo,
    pub state: FolderState,
    /// Mails ohne `\Deleted`.
    pub total: u32,
    pub unseen: u32,
    /// Zuletzt abgeglichen (Unix-Sekunden).
    pub synced_at: Option<i64>,
}

impl Folder {
    /// Anzeigename (dekodiert, letzter Teil der Hierarchie).
    pub fn display_name(&self) -> String {
        let decoded = franko_core::mailbox::decode_mutf7(&self.info.name);
        let (leaf, _) = franko_core::mailbox::leaf_and_depth(&decoded, self.info.delimiter);
        if franko_core::mailbox::is_inbox(&self.info.name) {
            franko_core::i18n::tr("Posteingang").to_owned()
        } else {
            leaf.to_owned()
        }
    }

    pub fn depth(&self) -> usize {
        franko_core::mailbox::leaf_and_depth(&self.info.name, self.info.delimiter).1
    }
}

/// Adresse aus dem ENVELOPE (roh).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Address {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mailbox: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host: Option<String>,
}

impl Address {
    /// `mailbox@host`, falls beides da ist.
    pub fn email(&self) -> Option<String> {
        match (&self.mailbox, &self.host) {
            (Some(m), Some(h)) => Some(format!("{m}@{h}")),
            (Some(m), None) => Some(m.clone()),
            _ => None,
        }
    }
}

/// ENVELOPE einer Mail (RFC 3501, 7.4.2), Texte roh.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Envelope {
    pub date: Option<String>,
    pub subject: Option<String>,
    pub from: Vec<Address>,
    pub sender: Vec<Address>,
    pub reply_to: Vec<Address>,
    pub to: Vec<Address>,
    pub cc: Vec<Address>,
    pub bcc: Vec<Address>,
    pub in_reply_to: Option<String>,
    pub message_id: Option<String>,
}

/// Ein Teil der MIME-Struktur (aus BODYSTRUCTURE).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Part {
    /// z. B. `text/plain`, `multipart/mixed` (klein geschrieben).
    pub mime: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub params: Vec<(String, String)>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub encoding: Option<String>,
    #[serde(default)]
    pub size: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub disposition: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub filename: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<Part>,
}

impl Part {
    /// Enthält die Mail Anhänge? Teile mit `attachment` oder einem Dateinamen außer Text-Teilen
    /// ohne Disposition.
    pub fn has_attachments(&self) -> bool {
        if !self.children.is_empty() {
            return self.children.iter().any(Part::has_attachments);
        }
        let disposition = self.disposition.as_deref().map(str::to_ascii_lowercase);
        match disposition.as_deref() {
            Some("attachment") => true,
            Some("inline") => false,
            _ => self.filename.is_some() && !self.mime.starts_with("text/"),
        }
    }
}

/// Kopfdaten einer Mail, wie sie der Erstsync holt.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct MessageHeader {
    pub uid: u32,
    pub modseq: u64,
    pub flags: Vec<String>,
    /// INTERNALDATE als Unix-Sekunden.
    pub internal_date: Option<i64>,
    pub size: u32,
    pub envelope: Envelope,
    pub structure: Option<Part>,
    /// Message-IDs aus `References` (ohne spitze Klammern), älteste zuerst.
    pub references: Vec<String>,
}

/// Neue Flags einer Mail.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlagUpdate {
    pub uid: u32,
    pub flags: Vec<String>,
    pub modseq: u64,
}

/// Zeile der Nachrichtenliste.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MessageSummary {
    pub id: i64,
    pub folder: FolderId,
    pub uid: u32,
    pub flags: Vec<String>,
    pub seen: bool,
    pub flagged: bool,
    pub subject: Option<String>,
    pub from: Vec<Address>,
    pub date: Option<String>,
    pub internal_date: Option<i64>,
    pub size: u32,
    pub has_attachments: bool,
    pub has_body: bool,
    /// Betreff, dekodiert (RFC 2047).
    pub subject_text: String,
    /// Absender für die Liste, dekodiert (Name, sonst Adresse).
    pub from_text: String,
    /// Ziel eines Verschiebens, das der Server noch nicht ausgeführt hat (M08). Die Mail
    /// erscheint dort; `folder`/`uid` adressieren sie bis dahin am alten Ort.
    pub moving_to: Option<FolderId>,
}

impl MessageSummary {
    /// Ordner, in dem die Mail erscheint.
    pub fn shown_folder(&self) -> FolderId {
        self.moving_to.unwrap_or(self.folder)
    }
}

/// Eine Mail beim Zusammenfassen einer Ansicht zu Konversationen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ThreadMark {
    pub mail: franko_core::thread::Mail,
    /// Ordner, in dem die Mail erscheint.
    pub folder: FolderId,
    pub internal_date: Option<i64>,
    pub seen: bool,
    pub flagged: bool,
    pub has_attachments: bool,
}

/// Verweise im Klartext: Betreff, Absender und Zustand einer Mail.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThreadRow {
    pub id: i64,
    pub folder: FolderId,
    pub message_id: Option<String>,
    pub in_reply_to: Option<String>,
    pub references: Vec<String>,
    pub subject_text: String,
    pub from_text: String,
    pub internal_date: Option<i64>,
    pub seen: bool,
    pub flagged: bool,
    pub has_attachments: bool,
}

/// Sortierung der Liste.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SortKey {
    #[default]
    Date,
    From,
    Subject,
    Size,
}

/// Was die Liste zeigt: Sortierung und Schnellfilter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ListQuery {
    pub sort: SortKey,
    /// Umgekehrte Reihenfolge (Datum/Größe: älteste/kleinste zuerst; Absender/Betreff: Z–A).
    pub reverse: bool,
    pub unread: bool,
    pub flagged: bool,
    pub attachments: bool,
    /// Nur Mails ab diesem Zeitpunkt (Unix-Sekunden, Eingangsdatum; Zeitraum der Suche).
    pub since: Option<i64>,
}

/// Eintrag der Offline-Warteschlange.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueuedAction {
    pub id: i64,
    pub action: franko_core::action::Action,
    pub attempts: u32,
}

/// Flag-Namen, die als eigene Spalte gespeichert werden (für schnelle Zähler und Filter).
pub(crate) fn has_flag(flags: &[String], name: &str) -> bool {
    flags.iter().any(|f| f.eq_ignore_ascii_case(name))
}
