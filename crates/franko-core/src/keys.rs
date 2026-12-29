//! Tastenkürzel (M08): Befehle mit Standard-Kürzeln laut Konzept, frei belegbar über
//! `[keys]` in `settings.toml` (nur Abweichungen werden gespeichert). Kürzel werden wie in der
//! Anwenderhilfe geschrieben: `Strg+Shift+R`, `Alt+1`, `Entf`, `Shift+Entf`. „Strg“ steht auf dem
//! Mac für Cmd. In der englischen Oberfläche heißen die Tasten wie in der englischen Hilfe
//! (`Ctrl+Shift+R`, `Del`).

use std::collections::BTreeMap;
use std::fmt;

use serde::{Deserialize, Serialize};

use crate::i18n::{Lang, current};

/// Befehle, die ein Tastenkürzel haben.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Command {
    NewMail,
    Reply,
    ReplyAll,
    Forward,
    Archive,
    Spam,
    NotSpam,
    Delete,
    DeleteForever,
    ToggleSeen,
    ToggleFlag,
    Undo,
    Search,
    SelectAll,
    /// Ordnerleiste aus- und wieder einblenden (M14).
    ToggleFolderPane,
    /// Gezeigte Ordner abgleichen und Wartendes senden.
    Refresh,
    Move1,
    Move2,
    Move3,
    Move4,
    Move5,
    Move6,
    Move7,
    Move8,
    Move9,
}

impl Command {
    pub const ALL: [Command; 25] = [
        Command::NewMail,
        Command::Reply,
        Command::ReplyAll,
        Command::Forward,
        Command::Archive,
        Command::Spam,
        Command::NotSpam,
        Command::Delete,
        Command::DeleteForever,
        Command::ToggleSeen,
        Command::ToggleFlag,
        Command::Undo,
        Command::Search,
        Command::SelectAll,
        Command::ToggleFolderPane,
        Command::Refresh,
        Command::Move1,
        Command::Move2,
        Command::Move3,
        Command::Move4,
        Command::Move5,
        Command::Move6,
        Command::Move7,
        Command::Move8,
        Command::Move9,
    ];

    /// Verschiebe-Knopf 1–9 (Index ab 0).
    pub fn move_button(self) -> Option<usize> {
        let i = Command::ALL.iter().position(|c| *c == self)?;
        let first = Command::ALL.iter().position(|c| *c == Command::Move1)?;
        i.checked_sub(first)
    }

    /// Name wie in der Anwenderhilfe (deutsch; Verschiebe-Knöpfe mit Platzhalter `{n}`).
    pub fn label(self) -> &'static str {
        match self {
            Command::NewMail => "Neue Mail",
            Command::Reply => "Antworten",
            Command::ReplyAll => "Allen antworten",
            Command::Forward => "Weiterleiten",
            Command::Archive => "Archivieren",
            Command::Spam => "Spam",
            Command::NotSpam => "Kein Spam",
            Command::Delete => "Löschen (in den Papierkorb)",
            Command::DeleteForever => "Endgültig löschen",
            Command::ToggleSeen => "Gelesen / ungelesen",
            Command::ToggleFlag => "Markieren / Markierung entfernen",
            Command::Undo => "Rückgängig",
            Command::Search => "Suchen",
            Command::SelectAll => "Alle auswählen",
            Command::ToggleFolderPane => "Ordnerleiste aus- und einblenden",
            Command::Refresh => "Senden und empfangen",
            _ => "Verschiebe-Knopf {n}",
        }
    }

    /// Standard-Kürzel laut Konzept.
    pub fn default_shortcut(self) -> Shortcut {
        let s = |text: &str| Shortcut::parse(text).unwrap_or_default();
        match self {
            Command::NewMail => s("Strg+N"),
            Command::Reply => s("Strg+R"),
            Command::ReplyAll => s("Strg+Shift+R"),
            Command::Forward => s("Strg+L"),
            Command::Archive => s("A"),
            Command::Spam => s("J"),
            Command::NotSpam => s("Shift+J"),
            Command::Delete => s("Entf"),
            Command::DeleteForever => s("Shift+Entf"),
            Command::ToggleSeen => s("M"),
            Command::ToggleFlag => s("S"),
            Command::Undo => s("Strg+Z"),
            Command::Search => s("Strg+F"),
            Command::SelectAll => s("Strg+A"),
            Command::ToggleFolderPane => s("F9"),
            Command::Refresh => s("F5"),
            other => {
                let n = other.move_button().unwrap_or(0) + 1;
                s(&format!("Alt+{n}"))
            }
        }
    }
}

/// Eine Tastenkombination. `key` ist ein Zeichen in Großbuchstaben (`R`, `1`) oder ein Name
/// (`Entf`, `Enter`, `F1` …).
#[derive(Debug, Clone, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Shortcut {
    /// Strg (Mac: Cmd).
    pub command: bool,
    pub shift: bool,
    pub alt: bool,
    pub key: String,
}

/// Benannte Tasten in der Schreibweise der Hilfe und ihre Synonyme.
const NAMED: &[(&str, &[&str])] = &[
    ("Entf", &["delete", "del", "entf"]),
    ("Rückschritt", &["backspace", "rückschritt"]),
    ("Enter", &["enter", "return", "eingabe"]),
    ("Esc", &["esc", "escape"]),
    ("Tab", &["tab"]),
    ("Leertaste", &["space", "leertaste", "leer"]),
    ("Pos1", &["home", "pos1"]),
    ("Ende", &["end", "ende"]),
    ("Bild↑", &["pageup", "page up", "bild↑", "bildauf"]),
    ("Bild↓", &["pagedown", "page down", "bild↓", "bildab"]),
    ("↑", &["up", "↑", "arrowup"]),
    ("↓", &["down", "↓", "arrowdown"]),
    ("←", &["left", "←", "arrowleft"]),
    ("→", &["right", "→", "arrowright"]),
];

impl Shortcut {
    /// Liest `Strg+Shift+R` (auch `Ctrl`, `Cmd`, `Umschalt`; Groß-/Kleinschreibung egal).
    pub fn parse(text: &str) -> Option<Shortcut> {
        let mut out = Shortcut::default();
        let parts: Vec<&str> = text.split('+').map(str::trim).collect();
        let (key, mods) = match parts.split_last() {
            // „Strg++“ meint die Plus-Taste.
            Some((k, rest)) if k.is_empty() && text.ends_with("++") => {
                ("+", &rest[..rest.len().saturating_sub(1)])
            }
            Some((k, rest)) => (*k, rest),
            None => return None,
        };
        for m in mods {
            match m.to_lowercase().as_str() {
                "strg" | "ctrl" | "cmd" | "control" | "command" => out.command = true,
                "shift" | "umschalt" => out.shift = true,
                "alt" | "option" | "opt" => out.alt = true,
                _ => return None,
            }
        }
        out.key = Self::normalize_key(key)?;
        Some(out)
    }

    /// Taste in der Schreibweise der Hilfe; `None` für Unbekanntes.
    pub fn normalize_key(key: &str) -> Option<String> {
        let lower = key.trim().to_lowercase();
        if lower.is_empty() {
            return None;
        }
        if let Some((name, _)) = NAMED.iter().find(|(_, syn)| syn.contains(&lower.as_str())) {
            return Some((*name).to_owned());
        }
        let mut chars = key.trim().chars();
        match (chars.next(), chars.next()) {
            (Some(c), None) => Some(c.to_uppercase().collect()),
            _ => {
                // Funktionstasten F1–F24.
                let n = lower.strip_prefix('f')?.parse::<u8>().ok()?;
                (1..=24).contains(&n).then(|| format!("F{n}"))
            }
        }
    }
}

/// Englische Namen der Tasten, die im Deutschen anders heißen (englische Hilfe).
const ENGLISH: &[(&str, &str)] = &[
    ("Entf", "Del"),
    ("Rückschritt", "Backspace"),
    ("Leertaste", "Space"),
    ("Pos1", "Home"),
    ("Ende", "End"),
    ("Bild↑", "Page Up"),
    ("Bild↓", "Page Down"),
];

impl Shortcut {
    /// Schreibweise in der Oberfläche einer Sprache: `Strg+Entf` bzw. `Ctrl+Del`.
    pub fn label_in(&self, lang: Lang) -> String {
        let mut out = String::new();
        if self.command {
            out.push_str(match lang {
                Lang::De => "Strg+",
                Lang::En => "Ctrl+",
            });
        }
        if self.alt {
            out.push_str("Alt+");
        }
        if self.shift {
            out.push_str("Shift+");
        }
        let key = match lang {
            Lang::De => None,
            Lang::En => ENGLISH
                .iter()
                .find(|(de, _)| *de == self.key)
                .map(|(_, en)| *en),
        };
        out.push_str(key.unwrap_or(&self.key));
        out
    }
}

/// In der Sprache der Oberfläche ([`Shortcut::label_in`]).
impl fmt::Display for Shortcut {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.label_in(current()))
    }
}

/// Abweichende Kürzel aus `[keys]`: Befehl → Kürzel als Text (leer = kein Kürzel).
pub type KeyOverrides = BTreeMap<Command, String>;

/// Aufgelöste Belegung: Abweichungen zuerst, dann die Standards, die nicht überschrieben sind und
/// deren Kürzel kein anderer Befehl übernommen hat.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Keymap {
    bindings: Vec<(Shortcut, Command)>,
}

impl Keymap {
    pub fn new(overrides: &KeyOverrides) -> Self {
        let mut bindings = Vec::new();
        for (command, text) in overrides {
            if let Some(s) = Shortcut::parse(text) {
                bindings.push((s, *command));
            }
        }
        for command in Command::ALL {
            if overrides.contains_key(&command) {
                continue;
            }
            let s = command.default_shortcut();
            if !bindings.iter().any(|(b, _)| *b == s) {
                bindings.push((s, command));
            }
        }
        Self { bindings }
    }

    /// Befehl zu einer gedrückten Kombination.
    pub fn lookup(&self, shortcut: &Shortcut) -> Option<Command> {
        self.bindings
            .iter()
            .find(|(s, _)| s == shortcut)
            .map(|(_, c)| *c)
    }

    /// Befehle, die dasselbe Kürzel wie `command` zugewiesen haben (Abweichung oder Standard).
    /// Bei Doppelbelegung gewinnt die Abweichung, sonst der erste Befehl.
    pub fn sharing(overrides: &KeyOverrides, command: Command) -> Vec<Command> {
        let assigned = |c: Command| match overrides.get(&c) {
            Some(text) => Shortcut::parse(text),
            None => Some(c.default_shortcut()),
        };
        let Some(mine) = assigned(command) else {
            return Vec::new();
        };
        Command::ALL
            .into_iter()
            .filter(|c| *c != command && assigned(*c).as_ref() == Some(&mine))
            .collect()
    }

    /// Kürzel eines Befehls (für Tooltips).
    pub fn shortcut(&self, command: Command) -> Option<&Shortcut> {
        self.bindings
            .iter()
            .find(|(_, c)| *c == command)
            .map(|(s, _)| s)
    }
}

impl Default for Keymap {
    fn default() -> Self {
        Self::new(&KeyOverrides::new())
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn parse_and_format_like_the_help() {
        for (text, shown) in [
            ("Strg+Shift+R", "Strg+Shift+R"),
            ("ctrl+shift+r", "Strg+Shift+R"),
            ("Cmd+Z", "Strg+Z"),
            ("Alt+1", "Alt+1"),
            ("Entf", "Entf"),
            ("Shift+Delete", "Shift+Entf"),
            ("a", "A"),
            ("F1", "F1"),
            ("Strg++", "Strg++"),
        ] {
            assert_eq!(Shortcut::parse(text).unwrap().to_string(), shown, "{text}");
        }
        for bad in ["", "Hyper+A", "Strg+", "F99", "AB"] {
            assert_eq!(Shortcut::parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn english_names_like_the_english_help() {
        for (text, de, en) in [
            ("Strg+Shift+R", "Strg+Shift+R", "Ctrl+Shift+R"),
            ("Shift+Entf", "Shift+Entf", "Shift+Del"),
            ("Alt+1", "Alt+1", "Alt+1"),
            ("Pos1", "Pos1", "Home"),
            ("Strg+Bild↓", "Strg+Bild↓", "Ctrl+Page Down"),
            ("Leertaste", "Leertaste", "Space"),
            ("Rückschritt", "Rückschritt", "Backspace"),
            ("Esc", "Esc", "Esc"),
        ] {
            let s = Shortcut::parse(text).unwrap();
            assert_eq!(s.label_in(Lang::De), de, "{text}");
            assert_eq!(s.label_in(Lang::En), en, "{text}");
            // Was die englische Oberfläche zeigt, lässt sich auch wieder eingeben.
            assert_eq!(Shortcut::parse(&s.label_in(Lang::En)), Some(s), "{text}");
        }
    }

    #[test]
    fn defaults_match_the_concept() {
        let map = Keymap::default();
        for (text, command) in [
            ("A", Command::Archive),
            ("J", Command::Spam),
            ("Shift+J", Command::NotSpam),
            ("Entf", Command::Delete),
            ("Shift+Entf", Command::DeleteForever),
            ("M", Command::ToggleSeen),
            ("S", Command::ToggleFlag),
            ("Strg+Z", Command::Undo),
            ("Strg+A", Command::SelectAll),
            ("F9", Command::ToggleFolderPane),
            ("Alt+1", Command::Move1),
            ("Alt+9", Command::Move9),
        ] {
            assert_eq!(map.lookup(&Shortcut::parse(text).unwrap()), Some(command));
        }
        assert_eq!(Command::Move3.move_button(), Some(2));
        assert_eq!(Command::Archive.move_button(), None);
    }

    #[test]
    fn overrides_win_and_take_over_the_key() {
        let mut o = KeyOverrides::new();
        o.insert(Command::Archive, "E".into());
        o.insert(Command::ToggleFlag, "M".into());
        o.insert(Command::Spam, String::new());
        let map = Keymap::new(&o);
        assert_eq!(
            map.lookup(&Shortcut::parse("E").unwrap()),
            Some(Command::Archive)
        );
        assert_eq!(map.lookup(&Shortcut::parse("A").unwrap()), None);
        // „M“ gehört jetzt dem Markieren, nicht mehr dem Gelesen-Umschalten.
        assert_eq!(
            map.lookup(&Shortcut::parse("M").unwrap()),
            Some(Command::ToggleFlag)
        );
        assert_eq!(map.shortcut(Command::ToggleSeen), None);
        // Leer = kein Kürzel.
        assert_eq!(map.lookup(&Shortcut::parse("J").unwrap()), None);
    }

    #[test]
    fn shared_shortcuts_are_found() {
        let mut o = KeyOverrides::new();
        assert!(Keymap::sharing(&o, Command::Archive).is_empty());
        o.insert(Command::ToggleFlag, "M".into());
        assert_eq!(
            Keymap::sharing(&o, Command::ToggleSeen),
            [Command::ToggleFlag]
        );
        assert_eq!(
            Keymap::sharing(&o, Command::ToggleFlag),
            [Command::ToggleSeen]
        );
        o.insert(Command::Spam, String::new());
        assert!(Keymap::sharing(&o, Command::Spam).is_empty(), "kein Kürzel");
    }

    #[test]
    fn every_command_has_a_label() {
        for c in Command::ALL {
            assert!(!c.label().is_empty());
        }
        assert_eq!(Command::Move4.label(), "Verschiebe-Knopf {n}");
    }
}
