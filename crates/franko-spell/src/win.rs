//! Rechtschreibung unter Windows über die Spell Checking API des Systems (`ISpellChecker`, ab
//! Windows 8; ADR 0008). Die Wörterbücher sind die Sprachpakete von Windows.
#![allow(unsafe_code)]

use std::collections::BTreeMap;

use windows::Win32::Globalization::{
    ISpellChecker, ISpellCheckerFactory, ISpellingError, SpellCheckerFactory,
};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
    IEnumString,
};
use windows::core::{HRESULT, HSTRING, PWSTR};

use crate::SpellChecker;

/// `S_OK`: Es gibt (noch) ein Element.
const S_OK: HRESULT = HRESULT(0);

/// Die Prüfung von Windows mit einem Prüfer je Sprache.
pub struct WindowsChecker {
    factory: ISpellCheckerFactory,
    checkers: BTreeMap<String, ISpellChecker>,
    languages: Vec<String>,
}

// SAFETY: Die Zeiger entstehen im Multithread-Apartment und werden nur in Threads benutzt, die
// `com()` vorher dort angemeldet hat (sonst bricht der Aufruf ab). Innerhalb dieses Apartments
// darf jeder Thread einen COM-Zeiger benutzen; ist die Klasse an ein anderes Apartment gebunden,
// liefert COM einen Proxy. Franko greift nur über einen Mutex zu – nie zwei Threads gleichzeitig.
unsafe impl Send for WindowsChecker {}

/// Meldet den aktuellen Thread im Multithread-Apartment an. `false`, wenn er schon in einem
/// Single-Thread-Apartment steckt – dann dürfen die Zeiger hier nicht benutzt werden.
fn com() -> bool {
    // SAFETY: Mehrfache Aufrufe je Thread sind erlaubt; `S_FALSE` heißt „schon angemeldet“.
    unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok()
}

/// Liest eine `IEnumString` aus und gibt jeden String frei.
fn strings(list: &IEnumString) -> Vec<String> {
    let mut out = Vec::new();
    loop {
        let mut item = [PWSTR::null()];
        let mut fetched = 0u32;
        // SAFETY: Ein Platz im Puffer; `fetched` zeigt auf eine gültige Zahl.
        let hr = unsafe { list.Next(&mut item, Some(&mut fetched)) };
        if hr != S_OK || fetched == 0 || item[0].is_null() {
            break;
        }
        // SAFETY: `Next` liefert einen nullterminierten UTF-16-String, den der Aufrufer mit
        // `CoTaskMemFree` freigibt; danach wird `item[0]` nicht mehr benutzt.
        unsafe {
            if let Ok(s) = item[0].to_string() {
                out.push(s);
            }
            CoTaskMemFree(Some(item[0].0 as *const core::ffi::c_void));
        }
    }
    out
}

impl WindowsChecker {
    /// `None`, wenn die API fehlt (vor Windows 8) oder nicht startet.
    pub fn open() -> Option<Self> {
        if !com() {
            return None;
        }
        // SAFETY: COM ist für diesen Thread angemeldet; die Klasse ist Teil von Windows.
        let factory: ISpellCheckerFactory =
            unsafe { CoCreateInstance(&SpellCheckerFactory, None, CLSCTX_INPROC_SERVER) }.ok()?;
        // SAFETY: `factory` ist gültig.
        let mut languages = unsafe { factory.SupportedLanguages() }
            .ok()
            .map(|list| strings(&list))
            .unwrap_or_default();
        languages.sort();
        languages.dedup();
        Some(Self {
            factory,
            checkers: BTreeMap::new(),
            languages,
        })
    }

    fn checker(&mut self, lang: &str) -> Option<&ISpellChecker> {
        if !self.languages.iter().any(|l| l == lang) {
            return None;
        }
        if !com() {
            return None;
        }
        if !self.checkers.contains_key(lang) {
            // SAFETY: gültige Fabrik, Sprache aus ihrer eigenen Liste.
            let checker = unsafe { self.factory.CreateSpellChecker(&HSTRING::from(lang)) }.ok()?;
            self.checkers.insert(lang.to_owned(), checker);
        }
        self.checkers.get(lang)
    }
}

impl SpellChecker for WindowsChecker {
    fn languages(&self) -> Vec<String> {
        self.languages.clone()
    }

    fn check_word(&mut self, lang: &str, word: &str) -> bool {
        let Some(checker) = self.checker(lang) else {
            return true;
        };
        // SAFETY: `checker` ist gültig, der Text ein gültiger nullterminierter String.
        let Ok(errors) = (unsafe { checker.Check(&HSTRING::from(word)) }) else {
            return true;
        };
        let mut first: Option<ISpellingError> = None;
        // SAFETY: Zeiger auf eine gültige `Option`, die `Next` füllt.
        let hr = unsafe { errors.Next(&mut first) };
        !(hr == S_OK && first.is_some())
    }

    fn suggest(&mut self, lang: &str, word: &str) -> Vec<String> {
        let Some(checker) = self.checker(lang) else {
            return Vec::new();
        };
        // SAFETY: `checker` ist gültig, der Text ein gültiger nullterminierter String.
        unsafe { checker.Suggest(&HSTRING::from(word)) }
            .ok()
            .map(|list| strings(&list))
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Mit dem deutschen Sprachpaket von Windows (übersprungen, wenn es fehlt).
    #[test]
    fn finds_feher_and_suggests_fehler() {
        let Some(mut w) = WindowsChecker::open() else {
            eprintln!("Spell Checking API fehlt – übersprungen");
            return;
        };
        let Some(de) = crate::best_language(&w.languages(), "de-DE") else {
            eprintln!("kein deutsches Wörterbuch – übersprungen");
            return;
        };
        assert!(w.check_word(&de, "Fehler"));
        assert!(!w.check_word(&de, "Feher"));
        assert!(w.suggest(&de, "Feher").iter().any(|s| s == "Fehler"));
        assert!(
            w.check_word("xx-XX", "nimporte"),
            "ohne Wörterbuch kein Fehler"
        );
    }
}
