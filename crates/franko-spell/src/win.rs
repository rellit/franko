//! Rechtschreibung unter Windows über die Spell Checking API des Systems (`ISpellChecker`, ab
//! Windows 8; ADR 0008). Die Wörterbücher sind die Sprachpakete von Windows.
#![allow(unsafe_code)]

use std::collections::BTreeMap;
use std::sync::mpsc;
use std::thread::JoinHandle;

use windows::Win32::Globalization::{
    ISpellChecker, ISpellCheckerFactory, ISpellingError, SpellCheckerFactory,
};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
    CoUninitialize, IEnumString,
};
use windows::core::{HRESULT, HSTRING, PWSTR};

use crate::SpellChecker;

/// `S_OK`: Es gibt (noch) ein Element.
const S_OK: HRESULT = HRESULT(0);

/// Auftrag an den COM-Thread.
enum Job {
    Check(String, String, mpsc::Sender<bool>),
    Suggest(String, String, mpsc::Sender<Vec<String>>),
}

/// Die Prüfung von Windows. Alle COM-Zeiger leben in einem eigenen Thread, der sie anlegt,
/// benutzt und vor seinem Ende selbst freigibt: Ein `Release` aus einem fremden Thread nach dem
/// Ende des Apartments (etwa beim Beenden eines Tokio-Laufzeitsystems) stürzte sonst ab.
pub struct WindowsChecker {
    jobs: Option<mpsc::Sender<Job>>,
    thread: Option<JoinHandle<()>>,
    languages: Vec<String>,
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

/// Fabrik und Prüfer je Sprache; existiert nur im COM-Thread.
struct Com {
    factory: ISpellCheckerFactory,
    checkers: BTreeMap<String, ISpellChecker>,
    languages: Vec<String>,
}

impl Com {
    fn open() -> Option<Self> {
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
        if !self.checkers.contains_key(lang) {
            // SAFETY: gültige Fabrik, Sprache aus ihrer eigenen Liste.
            let checker = unsafe { self.factory.CreateSpellChecker(&HSTRING::from(lang)) }.ok()?;
            self.checkers.insert(lang.to_owned(), checker);
        }
        self.checkers.get(lang)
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

/// Der COM-Thread: anmelden, Prüfer anlegen, Aufträge abarbeiten, bis der Besitzer geht; dann
/// alle Zeiger freigeben und abmelden – alles in diesem einen Thread.
fn serve(ready: mpsc::Sender<Option<Vec<String>>>, jobs: mpsc::Receiver<Job>) {
    // SAFETY: Erste COM-Anmeldung dieses (eigenen, frischen) Threads.
    if unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_err() {
        let _ = ready.send(None);
        return;
    }
    if let Some(mut com) = Com::open() {
        let _ = ready.send(Some(com.languages.clone()));
        for job in jobs {
            match job {
                Job::Check(lang, word, back) => {
                    let _ = back.send(com.check_word(&lang, &word));
                }
                Job::Suggest(lang, word, back) => {
                    let _ = back.send(com.suggest(&lang, &word));
                }
            }
        }
        drop(com);
    } else {
        let _ = ready.send(None);
    }
    // SAFETY: Gegenstück zur erfolgreichen Anmeldung oben; kein COM-Zeiger lebt mehr.
    unsafe { CoUninitialize() };
}

impl WindowsChecker {
    /// `None`, wenn die API fehlt (vor Windows 8) oder nicht startet.
    pub fn open() -> Option<Self> {
        let (ready_tx, ready) = mpsc::channel();
        let (jobs, jobs_rx) = mpsc::channel();
        let thread = std::thread::Builder::new()
            .name("franko-spell-com".into())
            .spawn(move || serve(ready_tx, jobs_rx))
            .ok()?;
        let Ok(Some(languages)) = ready.recv() else {
            let _ = thread.join();
            return None;
        };
        Some(Self {
            jobs: Some(jobs),
            thread: Some(thread),
            languages,
        })
    }

    fn ask<T>(&self, job: impl FnOnce(mpsc::Sender<T>) -> Job) -> Option<T> {
        let (back, answer) = mpsc::channel();
        self.jobs.as_ref()?.send(job(back)).ok()?;
        answer.recv().ok()
    }
}

impl Drop for WindowsChecker {
    fn drop(&mut self) {
        // Ende der Aufträge: Der Thread gibt seine Zeiger frei und meldet sich ab.
        self.jobs = None;
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl SpellChecker for WindowsChecker {
    fn languages(&self) -> Vec<String> {
        self.languages.clone()
    }

    fn check_word(&mut self, lang: &str, word: &str) -> bool {
        self.ask(|back| Job::Check(lang.to_owned(), word.to_owned(), back))
            .unwrap_or(true)
    }

    fn suggest(&mut self, lang: &str, word: &str) -> Vec<String> {
        self.ask(|back| Job::Suggest(lang.to_owned(), word.to_owned(), back))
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
