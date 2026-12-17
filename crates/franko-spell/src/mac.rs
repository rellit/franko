//! Rechtschreibung unter macOS über `NSSpellChecker` (ADR 0008): die Wörterbücher des Systems,
//! dieselben wie in jeder Mac-App. Die Aufrufe kommen aus Hintergrund-Threads ohne eigenen
//! Autorelease-Pool; jeder bekommt deshalb einen.
#![allow(unsafe_code)]

use objc2::rc::autoreleasepool;
use objc2_app_kit::NSSpellChecker;
use objc2_foundation::{NSRange, NSString};

use crate::SpellChecker;

/// Die Prüfung von macOS. Hält nur die Sprachen; den gemeinsamen Prüfer des Systems holt jeder
/// Aufruf neu (er ist ein Singleton).
pub struct MacChecker {
    /// Tag (`de-DE`) und Kennung des Systems (`de_DE` oder `de`).
    languages: Vec<(String, String)>,
}

impl MacChecker {
    /// `None` ohne Wörterbücher.
    pub fn open() -> Option<Self> {
        let mut languages: Vec<(String, String)> = autoreleasepool(|_| {
            NSSpellChecker::sharedSpellChecker()
                .availableLanguages()
                .iter()
                .map(|id| {
                    let id = id.to_string();
                    (id.replace('_', "-"), id)
                })
                .collect()
        });
        languages.sort();
        languages.dedup();
        (!languages.is_empty()).then_some(Self { languages })
    }

    fn system_id(&self, lang: &str) -> Option<&str> {
        self.languages
            .iter()
            .find(|(tag, _)| tag == lang)
            .map(|(_, id)| id.as_str())
    }
}

impl SpellChecker for MacChecker {
    fn languages(&self) -> Vec<String> {
        self.languages.iter().map(|(tag, _)| tag.clone()).collect()
    }

    fn check_word(&mut self, lang: &str, word: &str) -> bool {
        let Some(id) = self.system_id(lang) else {
            return true;
        };
        autoreleasepool(|_| {
            let checker = NSSpellChecker::sharedSpellChecker();
            let text = NSString::from_str(word);
            let lang = NSString::from_str(id);
            // SAFETY: `word_count` darf laut Apple-Dokumentation null sein.
            let range = unsafe {
                checker
                    .checkSpellingOfString_startingAt_language_wrap_inSpellDocumentWithTag_wordCount(
                        &text,
                        0,
                        Some(&lang),
                        false,
                        0,
                        std::ptr::null_mut(),
                    )
            };
            range.length == 0
        })
    }

    fn suggest(&mut self, lang: &str, word: &str) -> Vec<String> {
        let Some(id) = self.system_id(lang) else {
            return Vec::new();
        };
        autoreleasepool(|_| {
            let checker = NSSpellChecker::sharedSpellChecker();
            let text = NSString::from_str(word);
            let range = NSRange::new(0, text.length());
            checker
                .guessesForWordRange_inString_language_inSpellDocumentWithTag(
                    range,
                    &text,
                    Some(&NSString::from_str(id)),
                    0,
                )
                .map(|list| list.iter().map(|s| s.to_string()).collect())
                .unwrap_or_default()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Mit dem deutschen Wörterbuch von macOS (übersprungen, wenn es fehlt).
    #[test]
    fn finds_feher_and_suggests_fehler() {
        let Some(mut m) = MacChecker::open() else {
            eprintln!("keine Wörterbücher – übersprungen");
            return;
        };
        let Some(de) = crate::best_language(&m.languages(), "de-DE") else {
            eprintln!("kein deutsches Wörterbuch – übersprungen");
            return;
        };
        assert!(m.check_word(&de, "Fehler"));
        assert!(!m.check_word(&de, "Feher"));
        assert!(m.suggest(&de, "Feher").iter().any(|s| s == "Fehler"));
        assert!(
            m.check_word("xx-XX", "nimporte"),
            "ohne Wörterbuch kein Fehler"
        );
    }
}
