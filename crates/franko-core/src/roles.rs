//! Sonderordner als Rollen (Konzept „Ordnerbaum und Sonderordner“): Jede Rolle liest aus
//! beliebig vielen Quellordnern und schreibt in genau ein Standardziel.
//!
//! Zuordnung:
//! 1. Ordner mit Special-Use-Attribut (RFC 6154) gehören zur Rolle, der erste ist Standardziel.
//! 2. Ordner mit typischem Namen sind nur **Vorschläge**: Sie wirken erst, wenn der Nutzer sie
//!    anhakt. Ausnahme: Gibt es für eine Rolle keinen Server-Ordner und genau einen Vorschlag,
//!    gilt er (sonst hätte ein Server ohne SPECIAL-USE gar keine Sonderordner).
//! 3. Die Entscheidungen des Nutzers (angehakt, abgewählt, Ziel) stehen in [`FolderSettings`].
//!
//! Standardziel ist das vom Nutzer gewählte, sonst der erste Server-Ordner, sonst – wenn die
//! Rolle genau eine Quelle hat – diese. Bei mehreren Vorschlägen ohne Server-Ordner gibt es
//! ohne Bestätigung kein Ziel.

use serde::{Deserialize, Serialize};

use crate::mailbox::{decode_mutf7, is_inbox};

/// Rollen mit Quellordnern und Ziel; der Posteingang ist immer genau `INBOX`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SpecialRole {
    Drafts,
    Sent,
    Archive,
    Junk,
    Trash,
}

impl SpecialRole {
    /// Feste Reihenfolge im Ordnerbaum und auf der Einstellungsseite.
    pub const ALL: [SpecialRole; 5] = [
        SpecialRole::Drafts,
        SpecialRole::Sent,
        SpecialRole::Archive,
        SpecialRole::Junk,
        SpecialRole::Trash,
    ];

    /// Attribut nach RFC 6154, z. B. `\Sent`.
    pub fn attribute(self) -> &'static str {
        match self {
            SpecialRole::Drafts => "\\Drafts",
            SpecialRole::Sent => "\\Sent",
            SpecialRole::Archive => "\\Archive",
            SpecialRole::Junk => "\\Junk",
            SpecialRole::Trash => "\\Trash",
        }
    }

    pub fn from_attribute(attribute: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|r| r.attribute().eq_ignore_ascii_case(attribute.trim()))
    }

    /// Typische Ordnernamen (klein, dekodiert) in gängigen Sprachen. Erweitern: hier ergänzen,
    /// die Tests prüfen, dass kein Name zu zwei Rollen gehört.
    pub fn names(self) -> &'static [&'static str] {
        match self {
            SpecialRole::Drafts => &[
                "drafts",
                "draft",
                "entwürfe",
                "entwurf",
                "brouillons",
                "borradores",
                "bozze",
                "concepten",
                "utkast",
                "rascunhos",
            ],
            SpecialRole::Sent => &[
                "sent",
                "sent items",
                "sent messages",
                "sent mail",
                "gesendet",
                "gesendete objekte",
                "gesendete elemente",
                "gesendete nachrichten",
                "envoyés",
                "éléments envoyés",
                "messages envoyés",
                "enviados",
                "elementos enviados",
                "posta inviata",
                "inviata",
                "verzonden",
                "verzonden items",
                "skickat",
                "skickade objekt",
            ],
            SpecialRole::Archive => &[
                "archive", "archives", "archiv", "archief", "archivio", "archivo", "archivos",
                "arkiv",
            ],
            SpecialRole::Junk => &[
                "junk",
                "spam",
                "junk e-mail",
                "junk email",
                "junk-e-mail",
                "bulk mail",
                "courrier indésirable",
                "indésirables",
                "correo no deseado",
                "posta indesiderata",
                "ongewenste e-mail",
                "skräppost",
            ],
            SpecialRole::Trash => &[
                "trash",
                "bin",
                "deleted items",
                "deleted messages",
                "papierkorb",
                "gelöschte elemente",
                "gelöschte objekte",
                "corbeille",
                "papelera",
                "cestino",
                "prullenbak",
                "verwijderde items",
                "papperskorgen",
                "lixeira",
            ],
        }
    }

    /// Passt der Ordnername zu dieser Rolle? Oberste Ebene oder direkt unter `INBOX`
    /// (Courier/Cyrus: `INBOX.Sent`).
    pub fn matches_name(self, name: &str, delimiter: Option<char>) -> bool {
        let leaf = match delimiter.and_then(|d| name.split_once(d)) {
            Some((parent, rest))
                if is_inbox(parent) && delimiter.is_none_or(|d| !rest.contains(d)) =>
            {
                rest
            }
            Some(_) => return false,
            None => name,
        };
        let decoded = decode_mutf7(leaf).trim().to_lowercase();
        self.names().contains(&decoded.as_str())
    }
}

/// Was der Nutzer für eine Rolle entschieden hat.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct RoleChoice {
    /// Angehakte Vorschläge und von Hand zugeordnete Ordner.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub added: Vec<String>,
    /// Abgewählte Server-Ordner bzw. der abgewählte einzige Vorschlag.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub removed: Vec<String>,
    /// Vom Nutzer gewähltes Standardziel.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
}

impl RoleChoice {
    /// Nichts entschieden: Die Automatik gilt (wird nicht in die Datei geschrieben).
    pub fn is_empty(&self) -> bool {
        self.added.is_empty() && self.removed.is_empty() && self.target.is_none()
    }
}

/// Ordner-Einstellungen eines Kontos (`[account.folders]`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct FolderSettings {
    #[serde(skip_serializing_if = "RoleChoice::is_empty")]
    pub drafts: RoleChoice,
    #[serde(skip_serializing_if = "RoleChoice::is_empty")]
    pub sent: RoleChoice,
    #[serde(skip_serializing_if = "RoleChoice::is_empty")]
    pub archive: RoleChoice,
    #[serde(skip_serializing_if = "RoleChoice::is_empty")]
    pub junk: RoleChoice,
    #[serde(skip_serializing_if = "RoleChoice::is_empty")]
    pub trash: RoleChoice,
    /// Zugeordnete Ordner nicht noch einmal im Ordnerbaum zeigen.
    pub hide_assigned: bool,
    /// Standardziele zusätzlich am Server als Sonderordner markieren (Opt-in).
    pub mark_on_server: bool,
    /// Auch nicht abonnierte Ordner zeigen.
    pub show_all: bool,
    /// In der Ordnerleiste zugeklappte Ordner (Name am Server).
    #[serde(skip_serializing_if = "std::collections::BTreeSet::is_empty")]
    pub collapsed: std::collections::BTreeSet<String>,
}

impl Default for FolderSettings {
    fn default() -> Self {
        Self {
            drafts: RoleChoice::default(),
            sent: RoleChoice::default(),
            archive: RoleChoice::default(),
            junk: RoleChoice::default(),
            trash: RoleChoice::default(),
            hide_assigned: true,
            mark_on_server: false,
            show_all: false,
            collapsed: std::collections::BTreeSet::new(),
        }
    }
}

impl FolderSettings {
    pub fn choice(&self, role: SpecialRole) -> &RoleChoice {
        match role {
            SpecialRole::Drafts => &self.drafts,
            SpecialRole::Sent => &self.sent,
            SpecialRole::Archive => &self.archive,
            SpecialRole::Junk => &self.junk,
            SpecialRole::Trash => &self.trash,
        }
    }

    pub fn choice_mut(&mut self, role: SpecialRole) -> &mut RoleChoice {
        match role {
            SpecialRole::Drafts => &mut self.drafts,
            SpecialRole::Sent => &mut self.sent,
            SpecialRole::Archive => &mut self.archive,
            SpecialRole::Junk => &mut self.junk,
            SpecialRole::Trash => &mut self.trash,
        }
    }

    /// Hakt einen Ordner an oder ab. `current`: die aufgelöste Rolle vor der Änderung.
    pub fn set_source(&mut self, current: &Resolved, folder: &str, on: bool) {
        let origin = current
            .candidates
            .iter()
            .find(|c| c.name == folder)
            .map(|c| c.origin);
        let choice = self.choice_mut(current.role);
        choice.added.retain(|n| n != folder);
        choice.removed.retain(|n| n != folder);
        match (on, origin) {
            // Server-Ordner und der einzige Vorschlag gelten ohnehin: nur Abwahl merken.
            (true, Some(Origin::Server)) => {}
            (true, _) if current.auto == Some(folder.to_owned()) => {}
            (true, _) => choice.added.push(folder.to_owned()),
            (false, Some(Origin::Server)) => choice.removed.push(folder.to_owned()),
            (false, _) if current.auto == Some(folder.to_owned()) => {
                choice.removed.push(folder.to_owned());
            }
            (false, _) => {}
        }
        if !on && choice.target.as_deref() == Some(folder) {
            choice.target = None;
        }
    }

    /// Wählt das Standardziel (hakt den Ordner dabei an).
    pub fn set_target(&mut self, current: &Resolved, folder: &str) {
        let is_source = current
            .candidates
            .iter()
            .any(|c| c.name == folder && c.source);
        if !is_source {
            self.set_source(current, folder, true);
        }
        self.choice_mut(current.role).target = Some(folder.to_owned());
    }
}

/// Ein Ordner, wie ihn die Zuordnung braucht.
#[derive(Debug, Clone, Copy)]
pub struct FolderRef<'a> {
    pub name: &'a str,
    pub delimiter: Option<char>,
    pub special_use: Option<&'a str>,
    pub selectable: bool,
}

/// Woher ein Ordner in einer Rolle kommt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    /// Der Server kennzeichnet ihn (Special-Use).
    Server,
    /// Sein Name passt.
    Suggestion,
    /// Vom Nutzer zugeordnet.
    Added,
}

/// Ein Ordner, der für eine Rolle infrage kommt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    pub name: String,
    pub origin: Origin,
    /// Gehört zur Rolle (seine Mails werden angezeigt).
    pub source: bool,
}

/// Aufgelöste Rolle eines Kontos.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resolved {
    pub role: SpecialRole,
    /// Server-Ordner, dann Vorschläge, dann von Hand zugeordnete – je in Ordnerreihenfolge.
    pub candidates: Vec<Candidate>,
    pub target: Option<String>,
    /// Der einzige Vorschlag ohne Server-Ordner: gilt ohne Bestätigung, solange er nicht
    /// abgewählt ist.
    pub auto: Option<String>,
}

impl Resolved {
    /// Quellordner (Namen).
    pub fn sources(&self) -> impl Iterator<Item = &str> {
        self.candidates
            .iter()
            .filter(|c| c.source)
            .map(|c| c.name.as_str())
    }

    /// Mehrere Vorschläge, aber weder Quelle noch Ziel: Der Nutzer muss wählen.
    pub fn needs_choice(&self) -> bool {
        self.target.is_none() && self.candidates.len() > 1 && self.sources().next().is_none()
    }
}

/// Löst alle Rollen eines Kontos auf. Ein Ordner gehört höchstens zu einer Rolle: Server-Attribute
/// gehen vor, dann die Rollen in fester Reihenfolge.
pub fn resolve(folders: &[FolderRef<'_>], settings: &FolderSettings) -> Vec<Resolved> {
    let usable = |f: &&FolderRef<'_>| f.selectable && !is_inbox(f.name);
    let server_role = |f: &FolderRef<'_>| f.special_use.and_then(SpecialRole::from_attribute);
    let mut taken: Vec<&str> = folders
        .iter()
        .filter(usable)
        .filter(|f| server_role(f).is_some())
        .map(|f| f.name)
        .collect();
    let mut out = Vec::with_capacity(SpecialRole::ALL.len());
    for role in SpecialRole::ALL {
        let choice = settings.choice(role);
        let server: Vec<&str> = folders
            .iter()
            .filter(usable)
            .filter(|f| server_role(f) == Some(role))
            .map(|f| f.name)
            .collect();
        let suggestions: Vec<&str> = folders
            .iter()
            .filter(usable)
            .filter(|f| !taken.contains(&f.name) && role.matches_name(f.name, f.delimiter))
            .map(|f| f.name)
            .collect();
        // Einziger Vorschlag ohne Server-Ordner: gilt, solange er nicht abgewählt ist.
        let auto = (server.is_empty() && suggestions.len() == 1).then(|| suggestions[0].to_owned());
        let auto_on = auto.as_ref().filter(|n| !choice.removed.contains(n));
        let mut candidates: Vec<Candidate> = Vec::new();
        for name in &server {
            candidates.push(Candidate {
                name: (*name).to_owned(),
                origin: Origin::Server,
                source: !choice.removed.iter().any(|r| r == name),
            });
        }
        for name in &suggestions {
            candidates.push(Candidate {
                name: (*name).to_owned(),
                origin: Origin::Suggestion,
                source: choice.added.iter().any(|a| a == name)
                    || auto_on.map(String::as_str) == Some(*name),
            });
        }
        for f in folders.iter().filter(usable) {
            if choice.added.iter().any(|a| a == f.name)
                && !candidates.iter().any(|c| c.name == f.name)
                && !taken.contains(&f.name)
            {
                candidates.push(Candidate {
                    name: f.name.to_owned(),
                    origin: Origin::Added,
                    source: true,
                });
            }
        }
        let sources: Vec<&str> = candidates
            .iter()
            .filter(|c| c.source)
            .map(|c| c.name.as_str())
            .collect();
        let target = choice
            .target
            .as_deref()
            .filter(|t| sources.contains(t))
            .or_else(|| {
                candidates
                    .iter()
                    .find(|c| c.origin == Origin::Server && c.source)
                    .map(|c| c.name.as_str())
            })
            .or_else(|| (sources.len() == 1).then(|| sources[0]))
            .map(str::to_owned);
        for c in &candidates {
            if c.source && !taken.contains(&c.name.as_str()) {
                // Quellen sind für spätere Rollen vergeben (Namen leben in `folders`).
                if let Some(f) = folders.iter().find(|f| f.name == c.name) {
                    taken.push(f.name);
                }
            }
        }
        out.push(Resolved {
            role,
            candidates,
            target,
            auto,
        });
    }
    out
}

#[cfg(test)]
mod tests;
