//! Virtualisierte Liste (ADR 0005): ein `scrollable` mit Abstandshaltern oben und unten, dazwischen
//! nur die sichtbaren Zeilen plus Puffer. Die Zeilenhöhe ist fest.

use std::ops::Range;

use iced::widget::{Id, column, scrollable, space};
use iced::{Element, Length};

/// Zeilen über und unter dem sichtbaren Bereich, die mitgezeichnet werden.
pub const BUFFER: usize = 8;

/// Welche Zeilen gezeichnet werden: sichtbare plus `buffer` darüber und darunter.
pub fn visible(
    total: usize,
    row_height: f32,
    offset: f32,
    height: f32,
    buffer: usize,
) -> Range<usize> {
    if total == 0 || row_height <= 0.0 {
        return 0..0;
    }
    let offset = offset.max(0.0);
    let first = (offset / row_height).floor() as usize;
    let shown = (height.max(0.0) / row_height).ceil() as usize + 1;
    let start = first.saturating_sub(buffer).min(total);
    let end = first
        .saturating_add(shown)
        .saturating_add(buffer)
        .min(total);
    start..end.max(start)
}

/// Neuer Versatz, damit Zeile `index` ganz sichtbar ist; `None`, wenn sie es schon ist.
pub fn scroll_to_show(index: usize, row_height: f32, offset: f32, height: f32) -> Option<f32> {
    let top = index as f32 * row_height;
    let bottom = top + row_height;
    if top < offset {
        Some(top)
    } else if bottom > offset + height {
        Some((bottom - height).max(0.0))
    } else {
        None
    }
}

/// Zeilen pro Bildschirmseite (für Bild auf/ab).
pub fn page(row_height: f32, height: f32) -> usize {
    if row_height <= 0.0 {
        return 1;
    }
    ((height / row_height).floor() as usize).max(1)
}

/// Baut die Liste. `rows` liefert die Zeilen für `range` (in dieser Reihenfolge).
pub fn view<'a, M: 'a>(
    id: impl Into<Id>,
    total: usize,
    row_height: f32,
    range: Range<usize>,
    rows: impl IntoIterator<Item = Element<'a, M>>,
    on_scroll: impl Fn(scrollable::Viewport) -> M + 'a,
) -> Element<'a, M> {
    let above = range.start as f32 * row_height;
    let below = total.saturating_sub(range.end) as f32 * row_height;
    let mut col = column![space().height(above)].width(Length::Fill);
    for row in rows {
        col = col.push(row);
    }
    col = col.push(space().height(below));
    scrollable(col)
        .id(id)
        .on_scroll(on_scroll)
        .height(Length::Fill)
        .width(Length::Fill)
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn window_at_top_middle_and_end() {
        // 10 Zeilen à 62 px sichtbar (620 px).
        assert_eq!(visible(100_000, 62.0, 0.0, 620.0, 8), 0..19);
        let mid = visible(100_000, 62.0, 62.0 * 5000.0 + 10.0, 620.0, 8);
        assert_eq!(mid, 4992..5019);
        assert_eq!(
            visible(100_000, 62.0, 62.0 * 99_995.0, 620.0, 8),
            99_987..100_000
        );
    }

    #[test]
    fn window_edge_cases() {
        assert_eq!(visible(0, 62.0, 0.0, 620.0, 8), 0..0);
        assert_eq!(visible(3, 62.0, 0.0, 620.0, 8), 0..3);
        assert_eq!(visible(10, 0.0, 0.0, 620.0, 8), 0..0);
        // Versatz hinter dem Ende (Liste ist geschrumpft): leer statt Panik.
        assert_eq!(visible(10, 62.0, 62.0 * 50.0, 620.0, 2), 10..10);
        assert_eq!(visible(10, 62.0, -40.0, 620.0, 2), 0..10);
        // Höhe 0 (Fenster noch nicht gemessen): eine Zeile plus Puffer.
        assert_eq!(visible(100, 62.0, 0.0, 0.0, 2), 0..3);
    }

    #[test]
    fn scrolling_keeps_selection_visible() {
        assert_eq!(scroll_to_show(0, 62.0, 0.0, 620.0), None);
        assert_eq!(scroll_to_show(9, 62.0, 0.0, 620.0), None);
        assert_eq!(scroll_to_show(10, 62.0, 0.0, 620.0), Some(62.0));
        assert_eq!(scroll_to_show(3, 62.0, 620.0, 620.0), Some(186.0));
        assert_eq!(page(62.0, 620.0), 10);
        assert_eq!(page(62.0, 10.0), 1);
    }
}
