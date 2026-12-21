//! Textauswahl über mehrere Blöcke (B11): Positionen, Reihenfolge, ausgewählter Text, Wort- und
//! Absatzgrenzen für Doppel- und Dreifachklick. Ohne Darstellung – die liefert das Widget.
//!
//! Ein Block ist ein zusammenhängender Text (etwa eine Zitatebene einer Mail). Positionen sind
//! Byte-Versätze in ihrem Block und liegen immer auf Zeichengrenzen.

use std::ops::Range;

/// Stelle im Text: Block und Byte-Versatz darin.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Pos {
    pub block: usize,
    pub offset: usize,
}

impl Pos {
    pub const fn new(block: usize, offset: usize) -> Self {
        Self { block, offset }
    }
}

/// Auswahl von `anchor` (wo sie begann) bis `focus` (wo sie gerade endet), in beide Richtungen.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Selection {
    pub anchor: Pos,
    pub focus: Pos,
}

impl Selection {
    pub const fn new(anchor: Pos, focus: Pos) -> Self {
        Self { anchor, focus }
    }

    /// Leere Auswahl an einer Stelle.
    pub const fn caret(at: Pos) -> Self {
        Self::new(at, at)
    }

    /// Vordere Grenze.
    pub fn start(&self) -> Pos {
        self.anchor.min(self.focus)
    }

    /// Hintere Grenze.
    pub fn end(&self) -> Pos {
        self.anchor.max(self.focus)
    }

    pub fn is_empty(&self) -> bool {
        self.anchor == self.focus
    }

    /// Ausgewählter Byte-Bereich in Block `block` (Länge `len`); `None`, wenn der Block nicht
    /// betroffen ist. Ein Block mitten in der Auswahl ist ganz ausgewählt.
    pub fn in_block(&self, block: usize, len: usize) -> Option<Range<usize>> {
        let (start, end) = (self.start(), self.end());
        if self.is_empty() || block < start.block || block > end.block {
            return None;
        }
        let from = if block == start.block {
            start.offset.min(len)
        } else {
            0
        };
        let to = if block == end.block {
            end.offset.min(len)
        } else {
            len
        };
        Some(from..to.max(from))
    }

    /// Reicht die Auswahl über das Ende von Block `block` hinaus (in den nächsten)?
    pub fn crosses_end_of(&self, block: usize) -> bool {
        !self.is_empty() && self.start().block <= block && block < self.end().block
    }

    /// Ausgewählter Text; Blöcke werden mit einem Zeilenumbruch verbunden.
    pub fn text<S: AsRef<str>>(&self, blocks: &[S]) -> String {
        let mut out = String::new();
        if self.is_empty() {
            return out;
        }
        let (start, end) = (self.start(), self.end());
        for (index, block) in blocks.iter().enumerate() {
            if index < start.block || index > end.block {
                continue;
            }
            let text = block.as_ref();
            if let Some(range) = self.in_block(index, text.len()) {
                let from = floor_char(text, range.start);
                let to = floor_char(text, range.end);
                out.push_str(&text[from..to]);
            }
            if index < end.block {
                out.push('\n');
            }
        }
        out
    }

    /// Alles in diesen Blöcken.
    pub fn all<S: AsRef<str>>(blocks: &[S]) -> Self {
        let last = blocks.len().saturating_sub(1);
        let len = blocks.last().map_or(0, |b| b.as_ref().len());
        Self::new(Pos::new(0, 0), Pos::new(last, len))
    }
}

/// Rundet `offset` auf die Zeichengrenze davor (höchstens auf das Textende).
pub fn floor_char(text: &str, offset: usize) -> usize {
    let mut at = offset.min(text.len());
    while !text.is_char_boundary(at) {
        at -= 1;
    }
    at
}

/// Zeichenklasse für die Wortgrenzen.
#[derive(PartialEq, Eq)]
enum Class {
    Word,
    Space,
    Other(char),
}

fn class(c: char) -> Class {
    if c.is_alphanumeric() || c == '_' {
        Class::Word
    } else if c.is_whitespace() {
        Class::Space
    } else {
        Class::Other(c)
    }
}

/// Wort um `offset` (Doppelklick): eine Folge von Buchstaben und Ziffern, sonst eine Folge
/// gleicher Satzzeichen bzw. Leerraum. Zeilenumbrüche gehören nie dazu.
pub fn word_at(text: &str, offset: usize) -> Range<usize> {
    let at = floor_char(text, offset);
    // Hinter dem letzten Zeichen bzw. vor einem Zeilenumbruch zählt das Zeichen davor.
    let probe = match text[at..].chars().next() {
        Some(c) if c != '\n' => Some((at, c)),
        _ => text[..at]
            .char_indices()
            .next_back()
            .filter(|(_, c)| *c != '\n'),
    };
    let Some((at, c)) = probe else {
        return at..at;
    };
    let kind = class(c);
    let same = |c: char| c != '\n' && class(c) == kind;
    let start = text[..at]
        .char_indices()
        .rev()
        .take_while(|(_, c)| same(*c))
        .last()
        .map_or(at, |(i, _)| i);
    let end = text[at..]
        .char_indices()
        .take_while(|(_, c)| same(*c))
        .last()
        .map_or(at, |(i, c)| at + i + c.len_utf8());
    start..end
}

/// Absatz um `offset` (Dreifachklick): Text zwischen Leerzeilen, ohne die Umbrüche davor und
/// danach. Auf einer Leerzeile ist der Absatz leer.
pub fn paragraph_at(text: &str, offset: usize) -> Range<usize> {
    let at = floor_char(text, offset);
    let line = |at: usize| {
        let start = text[..at].rfind('\n').map_or(0, |i| i + 1);
        let end = text[at..].find('\n').map_or(text.len(), |i| at + i);
        start..end
    };
    let blank = |r: &Range<usize>| text[r.clone()].trim().is_empty();
    let here = line(at);
    if blank(&here) {
        return here.start..here.start;
    }
    let mut start = here.start;
    while start > 0 {
        let before = line(start - 1);
        if blank(&before) {
            break;
        }
        start = before.start;
    }
    let mut end = here.end;
    while end < text.len() {
        let after = line(end + 1);
        if blank(&after) {
            break;
        }
        end = after.end;
    }
    start..end
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sel(a: (usize, usize), f: (usize, usize)) -> Selection {
        Selection::new(Pos::new(a.0, a.1), Pos::new(f.0, f.1))
    }

    #[test]
    fn text_within_one_block() {
        let blocks = ["Hallo Welt"];
        assert_eq!(sel((0, 0), (0, 5)).text(&blocks), "Hallo");
        assert_eq!(
            sel((0, 10), (0, 6)).text(&blocks),
            "Welt",
            "rückwärts markiert"
        );
        assert_eq!(sel((0, 3), (0, 3)).text(&blocks), "", "leer");
    }

    #[test]
    fn text_over_blocks_joins_with_line_breaks() {
        let blocks = ["Erster Absatz", "> zitiert\n> weiter", "Antwort"];
        assert_eq!(
            sel((0, 7), (2, 3)).text(&blocks),
            "Absatz\n> zitiert\n> weiter\nAnt"
        );
        assert_eq!(
            sel((2, 3), (0, 7)).text(&blocks),
            "Absatz\n> zitiert\n> weiter\nAnt",
            "rückwärts über Blöcke"
        );
        assert_eq!(
            sel((0, 13), (1, 0)).text(&blocks),
            "\n",
            "nur der Übergang zwischen zwei Blöcken"
        );
    }

    #[test]
    fn block_ranges() {
        let s = sel((2, 4), (0, 3));
        assert_eq!(s.in_block(0, 10), Some(3..10));
        assert_eq!(s.in_block(1, 7), Some(0..7), "Block mitten in der Auswahl");
        assert_eq!(s.in_block(2, 9), Some(0..4));
        assert_eq!(s.in_block(3, 9), None);
        assert_eq!(sel((0, 2), (0, 2)).in_block(0, 9), None, "leer");
        assert_eq!(
            sel((0, 2), (0, 40)).in_block(0, 9),
            Some(2..9),
            "auf die Länge begrenzt"
        );
        assert!(s.crosses_end_of(0));
        assert!(s.crosses_end_of(1));
        assert!(!s.crosses_end_of(2));
    }

    #[test]
    fn select_all() {
        let blocks = ["eins", "zwei", "drei"];
        let all = Selection::all(&blocks);
        assert_eq!(all.text(&blocks), "eins\nzwei\ndrei");
        assert!(Selection::all::<&str>(&[]).is_empty());
    }

    #[test]
    fn multibyte_characters_stay_whole() {
        let blocks = ["Grüße 👋 aus Köln"];
        // Mitten im „ü“ (Byte 3) und mitten im Emoji: auf Zeichengrenzen abgerundet.
        assert_eq!(sel((0, 3), (0, 9)).text(&blocks), "üße ");
        assert_eq!(floor_char("👋", 2), 0);
        assert_eq!(floor_char("ab", 9), 2);
    }

    #[test]
    fn words() {
        let t = "Hallo, liebe Grüße_2026 – bis bald!";
        let word = |at: usize| &t[word_at(t, at)];
        assert_eq!(word(0), "Hallo");
        assert_eq!(word(3), "Hallo");
        assert_eq!(word(5), ",");
        assert_eq!(word(6), " ");
        assert_eq!(word(9), "liebe");
        assert_eq!(
            word(14),
            "Grüße_2026",
            "Umlaute und Unterstrich gehören zum Wort"
        );
        assert_eq!(word(t.len()), "!", "am Ende das letzte Zeichen");
        let t = "Zeile eins\nzwei";
        assert_eq!(&t[word_at(t, 10)], "eins", "vor dem Umbruch das Wort davor");
        assert_eq!(&t[word_at(t, 11)], "zwei");
        assert_eq!(word_at("", 0), 0..0);
        assert_eq!(word_at("a\n\nb", 2), 2..2, "Leerzeile");
    }

    #[test]
    fn paragraphs() {
        let t = "Erster Absatz,\nzweite Zeile.\n\nZweiter Absatz.\n \nDritter";
        let para = |at: usize| &t[paragraph_at(t, at)];
        assert_eq!(para(3), "Erster Absatz,\nzweite Zeile.");
        assert_eq!(para(20), "Erster Absatz,\nzweite Zeile.");
        assert_eq!(para(30), "Zweiter Absatz.");
        assert_eq!(para(t.len()), "Dritter");
        assert_eq!(para(28), "Erster Absatz,\nzweite Zeile.", "am Zeilenende");
        assert_eq!(paragraph_at(t, 29), 29..29, "auf der Leerzeile leer");
        assert_eq!(
            &"ohne Umbruch"[paragraph_at("ohne Umbruch", 4)],
            "ohne Umbruch"
        );
    }
}
