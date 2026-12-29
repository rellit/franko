//! Layout-Varianten des Hauptfensters (Konzept, Abschnitt „Layout-Varianten“): Lage der
//! Ordnerleiste, Anordnung von Liste und Vorschau, Listenzeilen, Dichte und Spalten der
//! einzeiligen Liste.

use serde::{Deserialize, Serialize};

/// Wo die Ordnerleiste steht.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum FolderPane {
    #[default]
    Left,
    Right,
    Hidden,
}

impl FolderPane {
    pub const ALL: [FolderPane; 3] = [FolderPane::Left, FolderPane::Right, FolderPane::Hidden];

    /// Beschriftung in den Einstellungen (deutsche Quelle für `tr`).
    pub fn label(self) -> &'static str {
        match self {
            FolderPane::Left => "Links",
            FolderPane::Right => "Rechts",
            FolderPane::Hidden => "Ausgeblendet",
        }
    }

    pub fn visible(self) -> bool {
        self != FolderPane::Hidden
    }
}

/// Wie Liste und Vorschau zueinander stehen.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ReadingPane {
    /// Vorschau rechts der Liste.
    #[default]
    Beside,
    /// Vorschau unter der Liste.
    Below,
    /// Keine Vorschau; Mails öffnen sich im eigenen Fenster.
    Off,
}

impl ReadingPane {
    pub const ALL: [ReadingPane; 3] = [ReadingPane::Beside, ReadingPane::Below, ReadingPane::Off];

    pub fn label(self) -> &'static str {
        match self {
            ReadingPane::Beside => "Nebeneinander",
            ReadingPane::Below => "Untereinander",
            ReadingPane::Off => "Nur Liste",
        }
    }
}

/// Form der Listenzeilen.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ListRows {
    /// Folgt dem Layout: zweizeilig bei „nebeneinander“, sonst einzeilig mit Spalten.
    #[default]
    Auto,
    TwoLine,
    OneLine,
}

impl ListRows {
    pub const ALL: [ListRows; 3] = [ListRows::Auto, ListRows::TwoLine, ListRows::OneLine];

    pub fn label(self) -> &'static str {
        match self {
            ListRows::Auto => "Wie das Layout",
            ListRows::TwoLine => "Zweizeilig",
            ListRows::OneLine => "Einzeilig mit Spalten",
        }
    }

    /// Einzeilig mit Spalten in diesem Layout?
    pub fn one_line(self, pane: ReadingPane) -> bool {
        match self {
            ListRows::Auto => pane != ReadingPane::Beside,
            ListRows::TwoLine => false,
            ListRows::OneLine => true,
        }
    }
}

/// Dichte der Liste und der Ordnerleiste.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Density {
    #[default]
    Comfortable,
    Compact,
}

impl Density {
    pub const ALL: [Density; 2] = [Density::Comfortable, Density::Compact];

    pub fn label(self) -> &'static str {
        match self {
            Density::Comfortable => "Komfortabel",
            Density::Compact => "Kompakt",
        }
    }
}

/// Abstand in der Ordnerleiste zwischen dem letzten Ordner eines Kontos und dem Namen des
/// nächsten.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum AccountGap {
    #[default]
    None,
    Medium,
    Large,
}

impl AccountGap {
    pub const ALL: [AccountGap; 3] = [AccountGap::None, AccountGap::Medium, AccountGap::Large];

    pub fn label(self) -> &'static str {
        match self {
            AccountGap::None => "Kein",
            AccountGap::Medium => "Mittel",
            AccountGap::Large => "Groß",
        }
    }
}

/// Spalten der einzeiligen Liste.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Column {
    From,
    Subject,
    Folder,
    Date,
    Size,
}

impl Column {
    pub const ALL: [Column; 5] = [
        Column::From,
        Column::Subject,
        Column::Folder,
        Column::Date,
        Column::Size,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Column::From => "Absender",
            Column::Subject => "Betreff",
            Column::Folder => "Ordner",
            Column::Date => "Datum",
            Column::Size => "Größe",
        }
    }

    /// Der Betreff bleibt immer sichtbar (er füllt die Zeile).
    pub fn can_hide(self) -> bool {
        self != Column::Subject
    }
}

/// Sichtbare Spalten in ihrer Reihenfolge.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Columns(Vec<Column>);

impl Default for Columns {
    fn default() -> Self {
        Self(vec![Column::From, Column::Subject, Column::Date])
    }
}

impl Columns {
    /// Sichtbare Spalten; ohne Betreff oder doppelt Eingetragenes wird bereinigt.
    pub fn visible(&self) -> Vec<Column> {
        let mut out: Vec<Column> = Vec::new();
        for c in &self.0 {
            if !out.contains(c) {
                out.push(*c);
            }
        }
        if !out.contains(&Column::Subject) {
            out.insert(out.len().min(1), Column::Subject);
        }
        out
    }

    pub fn shows(&self, column: Column) -> bool {
        self.visible().contains(&column)
    }

    /// Spalte ein- oder ausblenden; eingeblendete kommen ans Ende.
    pub fn toggle(&mut self, column: Column) {
        let mut v = self.visible();
        if let Some(i) = v.iter().position(|c| *c == column) {
            if column.can_hide() {
                v.remove(i);
            }
        } else {
            v.push(column);
        }
        self.0 = v;
    }

    /// Verschiebt `column` an die Stelle von `target` (Drag & Drop auf einen Spaltenkopf).
    pub fn move_to(&mut self, column: Column, target: Column) {
        let mut v = self.visible();
        let (Some(from), Some(to)) = (
            v.iter().position(|c| *c == column),
            v.iter().position(|c| *c == target),
        ) else {
            return;
        };
        if from == to {
            return;
        }
        let c = v.remove(from);
        v.insert(to, c);
        self.0 = v;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_follow_the_layout() {
        assert!(!ListRows::Auto.one_line(ReadingPane::Beside));
        assert!(ListRows::Auto.one_line(ReadingPane::Below));
        assert!(ListRows::Auto.one_line(ReadingPane::Off));
        assert!(ListRows::OneLine.one_line(ReadingPane::Beside));
        assert!(!ListRows::TwoLine.one_line(ReadingPane::Below));
    }

    #[test]
    fn subject_cannot_be_hidden() {
        let mut c = Columns::default();
        c.toggle(Column::Subject);
        assert!(c.shows(Column::Subject));
        c.toggle(Column::From);
        assert_eq!(c.visible(), [Column::Subject, Column::Date]);
        c.toggle(Column::Size);
        assert_eq!(c.visible(), [Column::Subject, Column::Date, Column::Size]);
    }

    #[test]
    fn columns_move_onto_their_target() {
        let mut c = Columns::default();
        c.move_to(Column::Date, Column::From);
        assert_eq!(c.visible(), [Column::Date, Column::From, Column::Subject]);
        c.move_to(Column::Date, Column::Subject);
        assert_eq!(c.visible(), [Column::From, Column::Subject, Column::Date]);
        // Unsichtbare Spalten bewegen nichts.
        c.move_to(Column::Size, Column::From);
        assert_eq!(c.visible(), [Column::From, Column::Subject, Column::Date]);
    }

    #[test]
    fn broken_lists_are_repaired() {
        let c = Columns(vec![Column::Date, Column::Date]);
        assert_eq!(c.visible(), [Column::Date, Column::Subject]);
    }
}
