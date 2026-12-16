//! Sprache der Oberfläche: Deutsch und Englisch (ADR 0013).
//!
//! Deutsch ist die Quellsprache: Der Code schreibt deutsche Texte und übersetzt sie dort, wo sie
//! angezeigt werden, mit [`tr`] bzw. [`trf`]. Die englischen Texte stehen im Katalog unter
//! `crates/franko-core/i18n/en/*.txt` (eine Datei je Bereich; `build.rs` nimmt alle auf):
//!
//! ```text
//! # Kommentar
//! Details anzeigen
//! = Show details
//!
//! {n} Mails werden gesendet …
//! = Sending {n} emails …
//! ```
//!
//! Ein Eintrag ist die deutsche Zeile und darunter die englische mit `= ` davor; `\n` steht für
//! einen Zeilenumbruch. Platzhalter `{name}` kommen in beiden Fassungen gleich vor.
//!
//! Die Sprache gilt für den ganzen Prozess ([`set`]). Fehlt im Englischen ein Eintrag, bleibt der
//! deutsche Text stehen, und [`missing`] merkt ihn sich – die Tests der englischen Oberfläche
//! prüfen damit, dass nichts fehlt.

use std::collections::{BTreeSet, HashMap};
use std::fmt::Display;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Mutex, OnceLock};

use serde::{Deserialize, Serialize};

/// Sprache der Oberfläche.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Lang {
    #[default]
    De,
    En,
}

/// Einstellung „Sprache“.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Language {
    /// Wie das System: Deutsch bei deutschem System, sonst Englisch (Default).
    #[default]
    System,
    German,
    English,
}

impl Language {
    /// Löst die Einstellung gegen die Sprache des Systems auf (BCP-47 wie `de-DE` oder POSIX wie
    /// `de_AT.UTF-8`; `None`, wenn das System nichts meldet).
    pub fn resolve(self, system: Option<&str>) -> Lang {
        match self {
            Self::German => Lang::De,
            Self::English => Lang::En,
            Self::System => system.map_or(Lang::En, from_locale),
        }
    }
}

/// Deutsch für alles, was mit `de` beginnt, sonst Englisch.
pub fn from_locale(tag: &str) -> Lang {
    let tag = tag.trim().to_ascii_lowercase();
    let language = tag.split(['-', '_', '.', '@']).next().unwrap_or_default();
    if language == "de" { Lang::De } else { Lang::En }
}

static LANG: AtomicU8 = AtomicU8::new(0);

/// Setzt die Sprache für den ganzen Prozess.
pub fn set(lang: Lang) {
    LANG.store(
        match lang {
            Lang::De => 0,
            Lang::En => 1,
        },
        Ordering::Relaxed,
    );
}

/// Die aktuelle Sprache.
pub fn current() -> Lang {
    match LANG.load(Ordering::Relaxed) {
        1 => Lang::En,
        _ => Lang::De,
    }
}

/// Übersetzt einen deutschen Text in die aktuelle Sprache.
pub fn tr(de: &'static str) -> &'static str {
    match current() {
        Lang::De => de,
        Lang::En => catalog().get(de).copied().unwrap_or_else(|| {
            miss(de);
            de
        }),
    }
}

/// Wie [`tr`], für Texte, die erst zur Laufzeit feststehen (z. B. eine Fehlermeldung aus einer
/// anderen Crate). Unbekannte Texte bleiben unverändert und gelten nicht als fehlend.
pub fn tr_dyn(de: &str) -> String {
    match current() {
        Lang::De => de.to_owned(),
        Lang::En => catalog()
            .get(de)
            .map_or_else(|| de.to_owned(), |en| (*en).to_owned()),
    }
}

/// Übersetzt eine Vorlage mit Platzhaltern `{name}` und setzt die Werte ein.
pub fn trf(de: &'static str, args: &[(&str, &dyn Display)]) -> String {
    fill(tr(de), args)
}

/// Setzt Werte in die Platzhalter einer Vorlage ein.
pub fn fill(template: &str, args: &[(&str, &dyn Display)]) -> String {
    let mut out = template.to_owned();
    for (name, value) in args {
        out = out.replace(&format!("{{{name}}}"), &value.to_string());
    }
    out
}

/// Ganze Zahl mit Tausendertrennzeichen der Sprache („1.500“ bzw. „1,500“).
pub fn number(n: u64) -> String {
    number_in(current(), n)
}

/// Wie [`number`], für eine bestimmte Sprache.
pub fn number_in(lang: Lang, n: u64) -> String {
    let separator = match lang {
        Lang::De => '.',
        Lang::En => ',',
    };
    let digits = n.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(separator);
        }
        out.push(c);
    }
    out
}

/// Deutsche Texte, die im Englischen gefehlt haben, seit dem letzten Aufruf.
pub fn missing() -> Vec<String> {
    let mut misses = misses()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    std::mem::take(&mut *misses).into_iter().collect()
}

fn misses() -> &'static Mutex<BTreeSet<String>> {
    static MISSES: OnceLock<Mutex<BTreeSet<String>>> = OnceLock::new();
    MISSES.get_or_init(Mutex::default)
}

fn miss(de: &str) {
    if let Ok(mut misses) = misses().lock() {
        misses.insert(de.to_owned());
    }
}

/// Alle Katalogdateien (Name, Inhalt), von `build.rs` eingesammelt.
const FILES: &[(&str, &str)] = include!(concat!(env!("OUT_DIR"), "/i18n_files.rs"));

fn catalog() -> &'static HashMap<&'static str, &'static str> {
    static CATALOG: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new();
    CATALOG.get_or_init(|| {
        let mut map = HashMap::new();
        for (_, text) in FILES {
            // Fehler im Katalog fallen im Test `catalog_is_well_formed` auf; hier zählt nur,
            // was sich lesen lässt.
            for entry in parse(text).into_iter().flatten() {
                map.insert(leak(entry.de), leak(entry.en));
            }
        }
        map
    })
}

/// Einmal pro Eintrag beim ersten Zugriff; Texte mit `\n` brauchen eine eigene Kopie.
fn leak(text: std::borrow::Cow<'static, str>) -> &'static str {
    match text {
        std::borrow::Cow::Borrowed(s) => s,
        std::borrow::Cow::Owned(s) => Box::leak(s.into_boxed_str()),
    }
}

/// Ein Eintrag des Katalogs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub line: usize,
    pub de: std::borrow::Cow<'static, str>,
    pub en: std::borrow::Cow<'static, str>,
}

/// Fehler in einer Katalogdatei.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CatalogError {
    #[error("Zeile {0}: englische Zeile (`= …`) fehlt")]
    MissingEnglish(usize),
    #[error("Zeile {0}: englische Zeile ohne deutsche davor")]
    MissingGerman(usize),
    #[error("Zeile {0}: Platzhalter verschieden ({1:?} / {2:?})")]
    Placeholders(usize, Vec<String>, Vec<String>),
}

/// Liest eine Katalogdatei.
pub fn parse(text: &'static str) -> Vec<Result<Entry, CatalogError>> {
    let mut out = Vec::new();
    let mut german: Option<(usize, &'static str)> = None;
    for (i, raw) in text.lines().enumerate() {
        let line = i + 1;
        let trimmed = raw.trim_end();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            if let Some((at, _)) = german.take() {
                out.push(Err(CatalogError::MissingEnglish(at)));
            }
            continue;
        }
        if let Some(en) = trimmed
            .strip_prefix("= ")
            .or_else(|| (trimmed == "=").then_some(""))
        {
            match german.take() {
                Some((at, de)) => {
                    let (de, en) = (unescape(de), unescape(en));
                    let (a, b) = (placeholders(&de), placeholders(&en));
                    out.push(if a == b {
                        Ok(Entry { line: at, de, en })
                    } else {
                        Err(CatalogError::Placeholders(at, a, b))
                    });
                }
                None => out.push(Err(CatalogError::MissingGerman(line))),
            }
        } else if let Some((at, _)) = german.replace((line, trimmed)) {
            out.push(Err(CatalogError::MissingEnglish(at)));
        }
    }
    if let Some((at, _)) = german {
        out.push(Err(CatalogError::MissingEnglish(at)));
    }
    out
}

fn unescape(text: &'static str) -> std::borrow::Cow<'static, str> {
    if text.contains("\\n") {
        std::borrow::Cow::Owned(text.replace("\\n", "\n"))
    } else {
        std::borrow::Cow::Borrowed(text)
    }
}

/// Platzhalter `{name}` einer Vorlage, sortiert.
pub fn placeholders(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find('{') {
        let after = &rest[start + 1..];
        match after.find('}') {
            Some(end)
                if !after[..end].is_empty()
                    && after[..end]
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '_') =>
            {
                out.push(after[..end].to_owned());
                rest = &after[end + 1..];
            }
            _ => rest = after,
        }
    }
    out.sort();
    out
}

/// Die eingebauten Katalogdateien, für Prüfungen.
pub fn files() -> &'static [(&'static str, &'static str)] {
    FILES
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locale_tags() {
        assert_eq!(from_locale("de-DE"), Lang::De);
        assert_eq!(from_locale("de_AT.UTF-8"), Lang::De);
        assert_eq!(from_locale("DE"), Lang::De);
        assert_eq!(from_locale("en-US"), Lang::En);
        assert_eq!(from_locale("fr_FR"), Lang::En);
        assert_eq!(
            from_locale("dsb"),
            Lang::En,
            "Niedersorbisch ist kein Deutsch"
        );
        assert_eq!(Language::System.resolve(None), Lang::En);
        assert_eq!(Language::System.resolve(Some("de-CH")), Lang::De);
        assert_eq!(Language::German.resolve(Some("en-GB")), Lang::De);
        assert_eq!(Language::English.resolve(Some("de-DE")), Lang::En);
    }

    #[test]
    fn parse_entries_comments_and_escapes() {
        let entries = parse(
            "# Kommentar\nDetails anzeigen\n= Show details\n\nZeile 1\\nZeile 2\n= Line 1\\nLine 2\n\n{n} Mails\n= {n} emails\n",
        );
        let ok: Vec<_> = entries.into_iter().map(Result::unwrap).collect();
        assert_eq!(ok.len(), 3);
        assert_eq!(ok[0].de, "Details anzeigen");
        assert_eq!(ok[0].en, "Show details");
        assert_eq!(ok[0].line, 2);
        assert_eq!(ok[1].en, "Line 1\nLine 2");
        assert_eq!(ok[2].en, "{n} emails");
    }

    #[test]
    fn parse_errors() {
        let errors: Vec<_> =
            parse("Ohne Übersetzung\n\n= ohne Deutsch\n{a} und {b}\n= {a} only\nletzte\n")
                .into_iter()
                .filter_map(Result::err)
                .collect();
        assert_eq!(
            errors,
            [
                CatalogError::MissingEnglish(1),
                CatalogError::MissingGerman(3),
                CatalogError::Placeholders(4, vec!["a".into(), "b".into()], vec!["a".into()]),
                CatalogError::MissingEnglish(6),
            ]
        );
    }

    #[test]
    fn placeholders_ignore_braces_without_names() {
        assert_eq!(placeholders("{n} von {total} {} {a-b}"), ["n", "total"]);
    }

    #[test]
    fn fill_and_numbers() {
        assert_eq!(
            fill(
                "{folder}: {n} von {total}",
                &[("folder", &"Archiv"), ("n", &3), ("total", &9)]
            ),
            "Archiv: 3 von 9"
        );
        assert_eq!(number_in(Lang::De, 1_234_567), "1.234.567");
        assert_eq!(number_in(Lang::De, 999), "999");
        assert_eq!(number_in(Lang::En, 4200), "4,200");
    }

    /// Jede Katalogdatei lässt sich lesen, und kein deutscher Text steht doppelt mit
    /// verschiedener Übersetzung.
    #[test]
    fn catalog_is_well_formed() {
        let mut seen: HashMap<String, (String, &str)> = HashMap::new();
        for (name, text) in files() {
            for entry in parse(text) {
                let entry = entry.unwrap_or_else(|e| panic!("{name}: {e}"));
                if let Some((en, other)) = seen.get(entry.de.as_ref()) {
                    assert_eq!(
                        en, &entry.en,
                        "{name} und {other}: „{}“ verschieden übersetzt",
                        entry.de
                    );
                }
                seen.insert(entry.de.to_string(), (entry.en.to_string(), name));
            }
        }
    }
}
