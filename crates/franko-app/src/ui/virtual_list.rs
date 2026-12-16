//! Virtualisierte Liste (ADR 0005): ein `scrollable` mit Abstandshaltern oben und unten, dazwischen
//! nur die sichtbaren Zeilen plus Puffer. Die Zeilenhöhe ist fest – oder, für aufgeklappte
//! Konversationen (M06), je Zeile über Präfixsummen (`offsets[i]` = Oberkante von Zeile `i`,
//! `offsets[n]` = Gesamthöhe).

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

/// Präfixsummen für Zeilenhöhen.
pub fn offsets(heights: impl IntoIterator<Item = f32>) -> Vec<f32> {
    let mut out = vec![0.0];
    let mut top = 0.0;
    for h in heights {
        top += h;
        out.push(top);
    }
    out
}

/// Wie [`visible`], mit Präfixsummen.
pub fn visible_at(offsets: &[f32], offset: f32, height: f32, buffer: usize) -> Range<usize> {
    let total = offsets.len().saturating_sub(1);
    if total == 0 {
        return 0..0;
    }
    let offset = offset.max(0.0);
    // Erste Zeile, deren Unterkante unter dem Versatz liegt.
    let first = offsets[1..].partition_point(|bottom| *bottom <= offset);
    let last = offsets[1..].partition_point(|bottom| *bottom < offset + height.max(0.0));
    let start = first.saturating_sub(buffer).min(total);
    let end = last.saturating_add(1).saturating_add(buffer).min(total);
    start..end.max(start)
}

/// Wie [`scroll_to_show`], mit Präfixsummen.
pub fn show_at(offsets: &[f32], index: usize, offset: f32, height: f32) -> Option<f32> {
    let (Some(top), Some(bottom)) = (offsets.get(index), offsets.get(index + 1)) else {
        return None;
    };
    if *top < offset {
        Some(*top)
    } else if *bottom > offset + height {
        Some((bottom - height).max(0.0))
    } else {
        None
    }
}

/// Wie [`view`], mit Präfixsummen.
pub fn view_at<'a, M: 'a>(
    id: impl Into<Id>,
    offsets: &[f32],
    range: Range<usize>,
    rows: impl IntoIterator<Item = Element<'a, M>>,
    on_scroll: impl Fn(scrollable::Viewport) -> M + 'a,
) -> Element<'a, M> {
    let total = offsets.last().copied().unwrap_or(0.0);
    let above = offsets.get(range.start).copied().unwrap_or(0.0);
    let below = (total - offsets.get(range.end).copied().unwrap_or(total)).max(0.0);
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
    fn mixed_heights() {
        // Zwei Zeilen à 62, drei aufgeklappte à 36, dann wieder 62.
        let o = offsets([62.0, 62.0, 36.0, 36.0, 36.0, 62.0]);
        assert_eq!(o, [0.0, 62.0, 124.0, 160.0, 196.0, 232.0, 294.0]);
        assert_eq!(visible_at(&o, 0.0, 100.0, 0), 0..2);
        assert_eq!(visible_at(&o, 130.0, 40.0, 0), 2..4);
        assert_eq!(visible_at(&o, 200.0, 1000.0, 1), 3..6);
        assert_eq!(visible_at(&o, 5000.0, 100.0, 0), 6..6);
        assert_eq!(visible_at(&[0.0], 0.0, 100.0, 2), 0..0);
        // Gleiche Höhen: wie `visible`.
        let uniform = offsets(std::iter::repeat_n(62.0, 1000));
        assert_eq!(
            visible_at(&uniform, 62.0 * 500.0 + 10.0, 620.0, 8),
            visible(1000, 62.0, 62.0 * 500.0 + 10.0, 620.0, 8)
        );
        assert_eq!(show_at(&o, 3, 0.0, 100.0), Some(96.0));
        assert_eq!(show_at(&o, 0, 100.0, 100.0), Some(0.0));
        assert_eq!(show_at(&o, 1, 0.0, 200.0), None);
        assert_eq!(show_at(&o, 9, 0.0, 200.0), None);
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
