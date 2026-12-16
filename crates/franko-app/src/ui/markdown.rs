//! Markdown beim Schreiben hervorheben (Modus *Formatiert*, M10): fett, kursiv, Code, Links,
//! Überschriften, Zitate, Listen. Zeilenweise, wie der Iced-Editor es verlangt; nur Code-Blöcke
//! (```) reichen über Zeilen.

use std::ops::Range;

use iced::advanced::text::highlighter::{Format, Highlighter};
use iced::{Color, Font, Theme};

use crate::ui::style;

/// Art einer Hervorhebung.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    Strong,
    Emphasis,
    Strike,
    Code,
    Link,
    Heading,
    Quote,
    /// Listenzeichen, Zaun eines Code-Blocks.
    Syntax,
}

/// Hervorhebungen einer Zeile. `fence`: Steht man in einem Code-Block (wird fortgeschrieben)?
pub fn marks(line: &str, fence: &mut bool) -> Vec<(Range<usize>, Mark)> {
    let all = 0..line.len();
    let trimmed = line.trim_start();
    let indent = line.len() - trimmed.len();
    if trimmed.starts_with("```") {
        *fence = !*fence;
        return vec![(all, Mark::Syntax)];
    }
    if *fence {
        return vec![(all, Mark::Code)];
    }
    let hashes = trimmed.chars().take_while(|c| *c == '#').count();
    if (1..=6).contains(&hashes) && trimmed[hashes..].starts_with(' ') {
        return vec![(all, Mark::Heading)];
    }
    if trimmed.starts_with('>') {
        return vec![(all, Mark::Quote)];
    }
    let mut out = Vec::new();
    let marker = list_marker(trimmed);
    if marker > 0 {
        out.push((indent..indent + marker, Mark::Syntax));
    }
    inline(line, indent + marker, &mut out);
    out
}

/// Länge von „- “, „* “, „+ “ oder „12. “ am Zeilenanfang (0 = keins).
fn list_marker(s: &str) -> usize {
    let b = s.as_bytes();
    if b.len() >= 2 && matches!(b[0], b'-' | b'*' | b'+') && b[1] == b' ' {
        return 2;
    }
    let digits = b.iter().take_while(|c| c.is_ascii_digit()).count();
    if digits > 0 && b.get(digits) == Some(&b'.') && b.get(digits + 1) == Some(&b' ') {
        return digits + 2;
    }
    0
}

fn inline(line: &str, from: usize, out: &mut Vec<(Range<usize>, Mark)>) {
    let b = line.as_bytes();
    let mut i = from;
    while i < b.len() {
        let rest = &line[i..];
        let found = if rest.starts_with('`') {
            closing(line, i + 1, "`").map(|end| (end + 1, Mark::Code))
        } else if rest.starts_with("**") || rest.starts_with("__") {
            closing(line, i + 2, &rest[..2]).map(|end| (end + 2, Mark::Strong))
        } else if rest.starts_with("~~") {
            closing(line, i + 2, "~~").map(|end| (end + 2, Mark::Strike))
        } else if (rest.starts_with('*') || rest.starts_with('_'))
            && rest[1..].starts_with(|c: char| !c.is_whitespace())
        {
            closing(line, i + 1, &rest[..1]).map(|end| (end + 1, Mark::Emphasis))
        } else if rest.starts_with('[') {
            link_end(line, i).map(|end| (end, Mark::Link))
        } else {
            None
        };
        match found {
            Some((end, mark)) => {
                out.push((i..end, mark));
                i = end;
            }
            None => i += rest.chars().next().map_or(1, char::len_utf8),
        }
    }
    // Nackte Webadressen außerhalb der Auszeichnung.
    for r in franko_mime::find_links(line) {
        if r.start >= from && !out.iter().any(|(o, _)| o.start < r.end && r.start < o.end) {
            out.push((r, Mark::Link));
        }
    }
    out.sort_by_key(|(r, _)| r.start);
}

/// Stelle des schließenden `marker` ab `from` (nicht direkt dahinter).
fn closing(line: &str, from: usize, marker: &str) -> Option<usize> {
    let pos = line.get(from..)?.find(marker)?;
    (pos > 0).then_some(from + pos)
}

/// Ende von `[Text](Ziel)` ab `start`.
fn link_end(line: &str, start: usize) -> Option<usize> {
    let close = start + line[start..].find("](")?;
    let end = close + 2 + line[close + 2..].find(')')?;
    Some(end + 1)
}

/// Hervorhebung für den Iced-Editor. Einstellung: an (Formatiert) oder aus (Nur Text).
#[derive(Debug)]
pub struct Markdown {
    enabled: bool,
    /// Code-Block offen am Anfang von Zeile i.
    fences: Vec<bool>,
    current: usize,
}

impl Highlighter for Markdown {
    type Settings = bool;
    type Highlight = Mark;
    type Iterator<'a> = std::vec::IntoIter<(Range<usize>, Mark)>;

    fn new(enabled: &bool) -> Self {
        Self {
            enabled: *enabled,
            fences: vec![false],
            current: 0,
        }
    }

    fn update(&mut self, enabled: &bool) {
        self.enabled = *enabled;
        self.fences = vec![false];
        self.current = 0;
    }

    fn change_line(&mut self, line: usize) {
        self.current = line.min(self.fences.len().saturating_sub(1));
        self.fences.truncate(self.current + 1);
    }

    fn highlight_line(&mut self, line: &str) -> Self::Iterator<'_> {
        let mut fence = self.fences.get(self.current).copied().unwrap_or(false);
        let out = if self.enabled {
            marks(line, &mut fence)
        } else {
            Vec::new()
        };
        self.current += 1;
        if self.fences.len() <= self.current {
            self.fences.push(fence);
        } else {
            self.fences[self.current] = fence;
        }
        out.into_iter()
    }

    fn current_line(&self) -> usize {
        self.current
    }
}

/// Aussehen einer Hervorhebung (Farben aus dem Theme, also aus den Design-Tokens).
pub fn format(mark: &Mark, theme: &Theme) -> Format<Font> {
    let palette = theme.palette();
    let muted = Color {
        a: 0.6,
        ..palette.text
    };
    match mark {
        Mark::Strong | Mark::Heading => Format {
            color: None,
            font: Some(style::INTER_SEMIBOLD),
        },
        Mark::Emphasis => Format {
            color: Some(palette.primary),
            font: Some(Font {
                style: iced::font::Style::Italic,
                ..style::INTER
            }),
        },
        Mark::Strike | Mark::Quote | Mark::Syntax => Format {
            color: Some(muted),
            font: None,
        },
        Mark::Code => Format {
            color: None,
            font: Some(Font::MONOSPACE),
        },
        Mark::Link => Format {
            color: Some(palette.primary),
            font: None,
        },
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    fn kinds(line: &str) -> Vec<(&str, Mark)> {
        let mut fence = false;
        marks(line, &mut fence)
            .into_iter()
            .map(|(r, m)| (&line[r], m))
            .collect()
    }

    #[test]
    fn inline_marks() {
        assert_eq!(
            kinds("der **Umfang** bleibt *so* und `x` ~~weg~~"),
            [
                ("**Umfang**", Mark::Strong),
                ("*so*", Mark::Emphasis),
                ("`x`", Mark::Code),
                ("~~weg~~", Mark::Strike)
            ]
        );
        assert_eq!(
            kinds("[Seite](https://a.de) und https://b.de/x"),
            [
                ("[Seite](https://a.de)", Mark::Link),
                ("https://b.de/x", Mark::Link)
            ]
        );
        assert_eq!(kinds("3 * 4 = 12"), []);
        assert_eq!(kinds("Größe: **ä**"), [("**ä**", Mark::Strong)]);
    }

    #[test]
    fn line_marks_and_code_blocks() {
        assert_eq!(kinds("# Titel"), [("# Titel", Mark::Heading)]);
        assert_eq!(kinds("#hashtag"), []);
        assert_eq!(kinds("> zitiert"), [("> zitiert", Mark::Quote)]);
        assert_eq!(
            kinds("  - Punkt **eins**"),
            [("- ", Mark::Syntax), ("**eins**", Mark::Strong)]
        );
        assert_eq!(kinds("12. Punkt"), [("12. ", Mark::Syntax)]);
        let mut fence = false;
        assert_eq!(marks("```", &mut fence), [(0..3, Mark::Syntax)]);
        assert!(fence);
        assert_eq!(marks("let **x**", &mut fence), [(0..9, Mark::Code)]);
        marks("```", &mut fence);
        assert!(!fence);
    }

    #[test]
    fn highlighter_follows_changed_lines() {
        let mut h = Markdown::new(&true);
        let lines = ["```", "**a**", "```", "**b**"];
        let all: Vec<Vec<Mark>> = lines
            .iter()
            .map(|l| h.highlight_line(l).map(|(_, m)| m).collect())
            .collect();
        assert_eq!(
            all,
            [
                vec![Mark::Syntax],
                vec![Mark::Code],
                vec![Mark::Syntax],
                vec![Mark::Strong]
            ]
        );
        // Zeile 1 ändert sich: ab dort neu, mit dem Zustand vom Anfang der Zeile.
        h.change_line(1);
        assert_eq!(h.current_line(), 1);
        let again: Vec<Mark> = h.highlight_line("x").map(|(_, m)| m).collect();
        assert_eq!(again, [Mark::Code]);
        let mut off = Markdown::new(&false);
        assert_eq!(off.highlight_line("**a**").count(), 0);
    }
}
