//! Hervorhebung im Verfassen-Editor (ADR 0007): Markdown im Modus *Formatiert* und
//! Rechtschreibfehler (Token `spellError`) in beiden Modi.
//!
//! Die Prüfung liefert die Menge der falsch geschriebenen Wörter (nicht Textstellen): So bleibt die
//! Markierung beim Tippen stimmig, bis die nächste Prüfung fertig ist. Welche Zeilen und Wörter
//! zählen, entscheidet dieselbe Regel wie bei der Prüfung ([`franko_spell::scan`]): keine Zitate,
//! keine Signatur, kein Code, keine Adressen.

use std::collections::BTreeSet;
use std::ops::Range;
use std::sync::Arc;

use iced::advanced::text::highlighter::{Format, Highlighter};
use iced::{Color, Font, Theme};

use super::markdown::{self, Mark};

/// Einstellungen des Editors: Modus und gefundene Fehler. Gleich, solange sich die Fassung
/// (`generation`) nicht ändert – das hält das Neu-Einfärben billig.
#[derive(Debug, Clone)]
pub struct Settings {
    pub formatted: bool,
    pub misspelled: Arc<BTreeSet<String>>,
    pub generation: u64,
}

impl PartialEq for Settings {
    fn eq(&self, other: &Self) -> bool {
        self.formatted == other.formatted && self.generation == other.generation
    }
}

/// Art einer Hervorhebung.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hl {
    Markdown(Mark),
    Spelling,
}

/// Zustand am Anfang einer Zeile.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct LineState {
    /// In einem Code-Block (```).
    fence: bool,
    /// Nach der Signatur-Trennzeile.
    signature: bool,
}

/// Fehlerwörter einer Zeile. Zitate, Code-Blöcke und Signatur haben keine.
pub fn spelling(
    line: &str,
    state_fence: bool,
    state_signature: bool,
    misspelled: &BTreeSet<String>,
) -> Vec<Range<usize>> {
    if misspelled.is_empty() || state_fence || state_signature {
        return Vec::new();
    }
    let trimmed = line.trim_start();
    if trimmed.starts_with('>') || trimmed.starts_with("```") || trimmed.starts_with("~~~") {
        return Vec::new();
    }
    franko_spell::scan::words(line)
        .into_iter()
        .filter(|r| misspelled.contains(&line[r.clone()]))
        .collect()
}

#[derive(Debug)]
pub struct ComposeHighlighter {
    settings: Settings,
    states: Vec<LineState>,
    current: usize,
}

impl Highlighter for ComposeHighlighter {
    type Settings = Settings;
    type Highlight = Hl;
    type Iterator<'a> = std::vec::IntoIter<(Range<usize>, Hl)>;

    fn new(settings: &Settings) -> Self {
        Self {
            settings: settings.clone(),
            states: vec![LineState::default()],
            current: 0,
        }
    }

    fn update(&mut self, settings: &Settings) {
        self.settings = settings.clone();
        self.states = vec![LineState::default()];
        self.current = 0;
    }

    fn change_line(&mut self, line: usize) {
        self.current = line.min(self.states.len().saturating_sub(1));
        self.states.truncate(self.current + 1);
    }

    fn highlight_line(&mut self, line: &str) -> Self::Iterator<'_> {
        let state = self.states.get(self.current).copied().unwrap_or_default();
        let mut next = state;
        let body = line.trim_end_matches('\r');
        let mut out: Vec<(Range<usize>, Hl)> = Vec::new();

        // Markdown (nur Formatiert); schreibt den Code-Block-Zustand fort.
        let mut fence = state.fence;
        if self.settings.formatted {
            out.extend(
                markdown::marks(body, &mut fence)
                    .into_iter()
                    .map(|(r, m)| (r, Hl::Markdown(m))),
            );
        } else if body.trim_start().starts_with("```") {
            fence = !fence;
        }
        next.fence = fence;
        if body == "-- " || body == "--" {
            next.signature = true;
        }

        // Fehlerwörter, aber nicht in Code oder Links.
        let spelled = spelling(
            body,
            state.fence,
            state.signature,
            &self.settings.misspelled,
        );
        for r in spelled {
            let blocked = out.iter().any(|(o, h)| {
                matches!(h, Hl::Markdown(Mark::Code | Mark::Link))
                    && o.start < r.end
                    && r.start < o.end
            });
            if !blocked {
                out.push((r, Hl::Spelling));
            }
        }
        // Überlappungen: der Editor malt in Reihenfolge, die Fehlerfarbe kommt zuletzt.
        out.sort_by_key(|(r, h)| (r.start, matches!(h, Hl::Spelling)));

        self.current += 1;
        if self.states.len() <= self.current {
            self.states.push(next);
        } else {
            self.states[self.current] = next;
        }
        out.into_iter()
    }

    fn current_line(&self) -> usize {
        self.current
    }
}

/// Aussehen: Markdown wie bisher, Fehler in der Fehlerfarbe (`spellError` → `danger`).
pub fn format(hl: &Hl, theme: &Theme) -> Format<Font> {
    match hl {
        Hl::Markdown(mark) => markdown::format(mark, theme),
        Hl::Spelling => Format {
            color: Some(Color {
                a: 1.0,
                ..theme.palette().danger
            }),
            font: None,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(text: &str, formatted: bool, bad: &[&str]) -> Vec<Vec<(String, Hl)>> {
        let settings = Settings {
            formatted,
            misspelled: Arc::new(bad.iter().map(|s| (*s).to_owned()).collect()),
            generation: 1,
        };
        let mut h = ComposeHighlighter::new(&settings);
        text.lines()
            .map(|line| {
                h.highlight_line(line)
                    .map(|(r, hl)| (line[r].to_owned(), hl))
                    .collect()
            })
            .collect()
    }

    fn spelled(lines: &[Vec<(String, Hl)>]) -> Vec<String> {
        lines
            .iter()
            .flatten()
            .filter(|(_, h)| *h == Hl::Spelling)
            .map(|(w, _)| w.clone())
            .collect()
    }

    #[test]
    fn marks_errors_but_not_in_quotes_code_or_signature() {
        let text = "Ein Feher hier.\n> Feher im Zitat\n```\nFeher im Code\n```\n`Feher` inline\n-- \nFeher in der Signatur";
        assert_eq!(spelled(&run(text, true, &["Feher"])), ["Feher"]);
        assert_eq!(
            spelled(&run(text, false, &["Feher"])),
            ["Feher"],
            "auch in Nur Text"
        );
    }

    #[test]
    fn markdown_and_spelling_together() {
        let lines = run("**fett** und Feher", true, &["Feher"]);
        assert!(lines[0].contains(&("**fett**".to_owned(), Hl::Markdown(Mark::Strong))));
        assert!(lines[0].contains(&("Feher".to_owned(), Hl::Spelling)));
    }

    #[test]
    fn plain_mode_without_errors_marks_nothing() {
        assert!(run("**fett** und so", false, &[]).iter().all(Vec::is_empty));
    }
}
