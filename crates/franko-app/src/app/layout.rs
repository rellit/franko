//! Layout-Varianten des Hauptfensters (M14): Ordnerleiste links/rechts/ausgeblendet, Liste und
//! Vorschau nebeneinander/untereinander/nur Liste, Listenzeilen, Dichte und die Spaltenköpfe der
//! einzeiligen Liste.

use franko_core::layout::{AccountGap, Column, Density, FolderPane, ListRows, ReadingPane};
use franko_store::SortKey;
use iced::Task;

use super::{Area, Franko, Message};

/// Nachrichten der Layout-Einstellungen und der Spaltenköpfe.
#[derive(Debug, Clone)]
pub enum LayoutMsg {
    FolderPane(FolderPane),
    ReadingPane(ReadingPane),
    ListRows(ListRows),
    Density(Density),
    AccountGap(AccountGap),
    /// F9: Ordnerleiste aus- bzw. wieder einblenden (auf ihrer vorigen Seite).
    ToggleFolderPane,
    /// Spalte ein- oder ausblenden (Kontextmenü der Spaltenköpfe).
    ToggleColumn(Column),
    /// Kontextmenü der Spaltenköpfe öffnen/schließen.
    ColumnMenu(bool),
    /// Maustaste auf einem Spaltenkopf gedrückt.
    ColumnPressed(Column),
    /// Maustaste über einem Spaltenkopf losgelassen: Klick sortiert, Ziehen verschiebt.
    ColumnReleased(Column),
}

/// Sortierung einer Spalte (Ordner sortiert nicht).
pub fn sort_key(column: Column) -> Option<SortKey> {
    match column {
        Column::From => Some(SortKey::From),
        Column::Subject => Some(SortKey::Subject),
        Column::Date => Some(SortKey::Date),
        Column::Size => Some(SortKey::Size),
        Column::Folder => None,
    }
}

/// Was das Hauptfenster über das Layout wissen muss.
#[derive(Debug, Clone)]
pub struct Layout {
    pub folders: FolderPane,
    pub reading: ReadingPane,
    pub one_line: bool,
    pub columns: Vec<Column>,
    /// Höhe der Liste im Layout „untereinander“.
    pub list_height: f32,
    /// Höhe einer Listenzeile (je nach Zeilenform und Dichte).
    pub row_height: f32,
    /// Spaltenkopf, der gerade gezogen wird.
    pub column_drag: Option<Column>,
    /// Kontextmenü der Spaltenköpfe offen.
    pub column_menu: bool,
}

/// Kleinste Höhe der Liste im Layout „untereinander“.
pub const LIST_HEIGHT_MIN: f32 = 120.0;
/// Platz, der unter der Liste mindestens für die Vorschau bleibt.
pub const PREVIEW_HEIGHT_MIN: f32 = 200.0;

/// Höhe der Liste „untereinander“: gespeichert oder Vorgabe, in den Grenzen des Fensters.
/// `room` ist die Höhe des Bereichs unter der Aktionsleiste.
pub fn list_height(room: f32, stored: Option<u32>, default: f32) -> f32 {
    let max = (room - 1.0 - PREVIEW_HEIGHT_MIN).max(LIST_HEIGHT_MIN);
    stored
        .map_or(default, |h| h as f32)
        .clamp(LIST_HEIGHT_MIN, max)
}

impl Franko {
    /// Höhe einer Listenzeile: einzeilig oder zweizeilig, in der gewählten Dichte.
    pub fn row_height(&self) -> f32 {
        if self.settings.appearance.one_line() {
            self.tokens.size.list_row_one_line
        } else {
            self.tokens.size.list_row_two_line
        }
    }

    /// Höhe einer Mail in einer aufgeklappten Konversation.
    pub fn member_height(&self) -> f32 {
        self.tokens.size.list_row_one_line
    }

    /// Höhe des Bereichs unter der Aktionsleiste und über der Statusleiste.
    fn content_height(&self) -> f32 {
        let t = &self.tokens.size;
        (self.main_height - t.toolbar_height - t.status_bar_height - 2.0).max(0.0)
    }

    /// Höhe der Liste im Layout „untereinander“.
    pub fn list_height(&self) -> f32 {
        list_height(
            self.content_height(),
            self.settings.appearance.list_height,
            self.base_tokens.size.list_height,
        )
    }

    /// Layout für die Ansicht.
    pub fn layout(&self) -> Layout {
        let a = &self.settings.appearance;
        Layout {
            folders: a.folder_pane,
            reading: a.reading_pane,
            one_line: a.one_line(),
            columns: a.columns.visible(),
            list_height: self.list_height(),
            row_height: self.row_height(),
            column_drag: self.column_drag,
            column_menu: self.column_menu,
        }
    }

    /// Zeilenhöhen haben sich geändert (Zeilenform, Dichte): Liste neu aufbauen.
    fn rows_changed(&mut self) -> Task<Message> {
        let (row, member) = (self.row_height(), self.member_height());
        self.list.flatten(row, member);
        let max = (self.list.total_height(row) - self.list.height).max(0.0);
        self.list.offset = self.list.offset.min(max);
        self.request_rows()
    }

    /// Tab überspringt ausgeblendete Bereiche.
    pub(super) fn fix_focus(&mut self) {
        let a = &self.settings.appearance;
        if self.focus == Area::Folders && !a.folder_pane.visible() {
            self.focus = Area::List;
        }
        if self.focus == Area::Preview && a.reading_pane == ReadingPane::Off {
            self.focus = Area::List;
        }
    }

    pub(super) fn layout_update(&mut self, msg: LayoutMsg) -> Task<Message> {
        let before = (self.row_height(), self.member_height());
        let a = &mut self.settings.appearance;
        match msg {
            LayoutMsg::FolderPane(pane) => {
                a.folder_pane = pane;
                if pane.visible() {
                    a.folder_pane_was = None;
                }
            }
            LayoutMsg::ToggleFolderPane => {
                if a.folder_pane.visible() {
                    a.folder_pane_was = Some(a.folder_pane);
                    a.folder_pane = FolderPane::Hidden;
                } else {
                    a.folder_pane = a.folder_pane_was.take().unwrap_or_default();
                }
            }
            LayoutMsg::ReadingPane(pane) => a.reading_pane = pane,
            LayoutMsg::ListRows(rows) => a.list_rows = rows,
            LayoutMsg::Density(density) => {
                a.density = density;
                self.tokens = self.base_tokens.with_density(density);
            }
            LayoutMsg::AccountGap(gap) => a.account_gap = gap,
            LayoutMsg::ToggleColumn(column) => a.columns.toggle(column),
            LayoutMsg::ColumnMenu(open) => {
                self.column_menu = open;
                return Task::none();
            }
            LayoutMsg::ColumnPressed(column) => {
                self.column_menu = false;
                self.column_drag = Some(column);
                return Task::none();
            }
            LayoutMsg::ColumnReleased(column) => {
                let Some(pressed) = self.column_drag.take() else {
                    return Task::none();
                };
                if pressed != column {
                    a.columns.move_to(pressed, column);
                } else if let Some(key) = sort_key(column) {
                    // Klick: danach sortieren; ein zweiter Klick kehrt die Reihenfolge um.
                    let message = if self.list.query.sort == key {
                        Message::ToggleReverse
                    } else {
                        Message::SetSort(key)
                    };
                    return self.update(message);
                } else {
                    return Task::none();
                }
            }
        }
        self.fix_focus();
        self.save_settings();
        if (self.row_height(), self.member_height()) != before {
            return self.rows_changed();
        }
        Task::none()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn list_height_stays_within_the_window() {
        assert_eq!(list_height(800.0, None, 320.0), 320.0);
        assert_eq!(list_height(800.0, Some(50), 320.0), LIST_HEIGHT_MIN);
        assert_eq!(list_height(800.0, Some(900), 320.0), 800.0 - 1.0 - 200.0);
        // Sehr kleines Fenster: die Liste behält ihre Mindesthöhe.
        assert_eq!(list_height(200.0, Some(300), 320.0), LIST_HEIGHT_MIN);
    }

    #[test]
    fn folder_column_does_not_sort() {
        assert_eq!(sort_key(Column::Folder), None);
        assert_eq!(sort_key(Column::Date), Some(SortKey::Date));
    }
}
