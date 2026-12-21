//! Rechtschreibung (M11, ADR 0007/0008): Prüfung mit den Wörterbüchern des Systems.
//!
//! - Linux: Hunspell-Wörterbücher mit der System-`libhunspell` ([`hunspell`]).
//! - Windows: Spell Checking API des Systems (`ISpellChecker`, [`win`]).
//! - macOS: `NSSpellChecker` ([`mac`]).
//!
//! Was geprüft wird, bestimmt [`scan`] (keine Zitate, Signatur, URLs, Adressen, Code); das
//! eigene Wörterbuch ([`user_dict`]) gilt auf allen Plattformen. Ohne Wörterbuch gibt es keine
//! Sprachen und keine Fehler – nie einen Absturz.

use std::ops::Range;

#[cfg(target_os = "linux")]
pub mod hunspell;
#[cfg(target_os = "macos")]
pub mod mac;
pub mod scan;
pub mod setup;
pub mod user_dict;
#[cfg(windows)]
pub mod win;

pub use user_dict::UserDictionary;

/// Eine Rechtschreibprüfung. Aufrufe dauern (Wörterbuch laden ~50 ms): nie im UI-Thread.
pub trait SpellChecker: Send {
    /// Sprachen mit Wörterbuch als Tags (`de-DE`, `en-US`), sortiert.
    fn languages(&self) -> Vec<String>;
    /// Ist das Wort richtig? Ohne Wörterbuch für `lang`: ja.
    fn check_word(&mut self, lang: &str, word: &str) -> bool;
    /// Vorschläge, beste zuerst.
    fn suggest(&mut self, lang: &str, word: &str) -> Vec<String>;
}

/// Keine Prüfung (kein Wörterbuch, nicht unterstützte Plattform).
#[derive(Debug, Default)]
pub struct NoChecker;

impl SpellChecker for NoChecker {
    fn languages(&self) -> Vec<String> {
        Vec::new()
    }
    fn check_word(&mut self, _lang: &str, _word: &str) -> bool {
        true
    }
    fn suggest(&mut self, _lang: &str, _word: &str) -> Vec<String> {
        Vec::new()
    }
}

/// Die Prüfung dieses Systems.
pub fn system() -> Box<dyn SpellChecker> {
    #[cfg(target_os = "linux")]
    if let Some(h) = hunspell::Hunspell::open() {
        return Box::new(h);
    }
    #[cfg(windows)]
    if let Some(w) = win::WindowsChecker::open() {
        return Box::new(w);
    }
    #[cfg(target_os = "macos")]
    if let Some(m) = mac::MacChecker::open() {
        return Box::new(m);
    }
    Box::new(NoChecker)
}

/// Was der Prüfung unter Linux fehlt (`libhunspell`, Wörterbücher); auf anderen Systemen nichts.
/// Sucht im Dateisystem und lädt die Bibliothek probeweise: nie im UI-Thread.
pub fn missing() -> setup::Missing {
    #[cfg(target_os = "linux")]
    {
        setup::Missing {
            library: !hunspell::library_loads(),
            dictionaries: hunspell::find_dictionaries(&hunspell::search_dirs()).is_empty(),
        }
    }
    #[cfg(not(target_os = "linux"))]
    {
        setup::Missing::default()
    }
}

/// Passende Sprache für einen Wunsch (`de` → `de-DE`, `de-AT` → `de-AT` oder `de-DE`).
pub fn best_language(available: &[String], wanted: &str) -> Option<String> {
    let wanted = wanted.replace('_', "-");
    if let Some(exact) = available.iter().find(|l| l.eq_ignore_ascii_case(&wanted)) {
        return Some(exact.clone());
    }
    let base = wanted.split('-').next().unwrap_or(&wanted).to_lowercase();
    available
        .iter()
        .find(|l| {
            l.split('-')
                .next()
                .is_some_and(|b| b.eq_ignore_ascii_case(&base))
        })
        .cloned()
}

/// Bereiche falsch geschriebener Wörter in `text`.
pub fn misspelled(
    checker: &mut dyn SpellChecker,
    user: &UserDictionary,
    lang: &str,
    text: &str,
) -> Vec<Range<usize>> {
    scan::words(text)
        .into_iter()
        .filter(|r| {
            let w = &text[r.clone()];
            !user.contains(w) && !checker.check_word(lang, w)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Kennt nur die Wörter einer Liste.
    struct ListChecker(Vec<&'static str>);

    impl SpellChecker for ListChecker {
        fn languages(&self) -> Vec<String> {
            vec!["de-DE".into()]
        }
        fn check_word(&mut self, _lang: &str, word: &str) -> bool {
            self.0.contains(&word)
        }
        fn suggest(&mut self, _lang: &str, _word: &str) -> Vec<String> {
            Vec::new()
        }
    }

    #[test]
    fn quotes_and_urls_stay_unmarked() {
        let mut c = ListChecker(vec!["Ein", "mit", "Link"]);
        let text = "Ein Feher mit Link https://feher.example\n> Feher im Zitat\n";
        let found: Vec<&str> = misspelled(&mut c, &UserDictionary::default(), "de-DE", text)
            .into_iter()
            .map(|r| &text[r])
            .collect();
        assert_eq!(found, ["Feher"]);
    }

    #[test]
    fn without_dictionary_nothing_is_wrong() {
        let mut c = NoChecker;
        assert!(misspelled(&mut c, &UserDictionary::default(), "de-DE", "Feher xqzt").is_empty());
        assert!(c.languages().is_empty());
    }

    #[test]
    fn language_fallback() {
        let available = vec!["de-DE".to_owned(), "en-GB".to_owned(), "en-US".to_owned()];
        assert_eq!(best_language(&available, "de_DE").as_deref(), Some("de-DE"));
        assert_eq!(best_language(&available, "de-AT").as_deref(), Some("de-DE"));
        assert_eq!(best_language(&available, "en").as_deref(), Some("en-GB"));
        assert_eq!(best_language(&available, "fr-FR"), None);
    }
}
