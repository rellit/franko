//! Linux: Hunspell-Wörterbücher des Systems mit der System-`libhunspell`, zur Laufzeit geladen
//! (ADR 0008, Weg L2 – ohne MPL-Freigabe für `spellbook`). Fehlt die Bibliothek oder ein
//! Wörterbuch, gibt es keine Sprachen, und die Prüfung bleibt aus.
#![allow(unsafe_code)]

use std::collections::HashMap;
use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::os::unix::ffi::OsStrExt as _;
use std::path::{Path, PathBuf};

use libloading::Library;

use crate::SpellChecker;

type Create = unsafe extern "C" fn(*const c_char, *const c_char) -> *mut c_void;
type Destroy = unsafe extern "C" fn(*mut c_void);
type Spell = unsafe extern "C" fn(*mut c_void, *const c_char) -> c_int;
type Suggest = unsafe extern "C" fn(*mut c_void, *mut *mut *mut c_char, *const c_char) -> c_int;
type FreeList = unsafe extern "C" fn(*mut c_void, *mut *mut *mut c_char, c_int);
type Encoding = unsafe extern "C" fn(*mut c_void) -> *mut c_char;

const LIBRARIES: &[&str] = &[
    "libhunspell-1.7.so.0",
    "libhunspell-1.7.so",
    "libhunspell-1.6.so.0",
    "libhunspell.so",
];

/// Ein gefundenes Wörterbuch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dictionary {
    /// Sprache als Tag (`de-DE`).
    pub lang: String,
    pub aff: PathBuf,
    pub dic: PathBuf,
}

/// Ordner, in denen Hunspell-Wörterbücher liegen.
pub fn search_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(paths) = std::env::var_os("DICPATH") {
        dirs.extend(std::env::split_paths(&paths));
    }
    if let Some(home) = std::env::var_os("HOME") {
        dirs.push(Path::new(&home).join(".local/share/hunspell"));
    }
    for d in [
        "/usr/share/hunspell",
        "/usr/share/myspell",
        "/usr/share/myspell/dicts",
        "/usr/local/share/hunspell",
    ] {
        dirs.push(PathBuf::from(d));
    }
    dirs
}

/// `de_DE_frami` → `de-DE`; `en_GB-large` → `en-GB`; `de` → `de`.
pub fn lang_tag(stem: &str) -> Option<String> {
    let mut parts = stem.split(['_', '-']);
    let lang = parts.next()?;
    if !(2..=3).contains(&lang.len()) || !lang.chars().all(|c| c.is_ascii_lowercase()) {
        return None;
    }
    match parts.next() {
        Some(region) if region.len() == 2 && region.chars().all(|c| c.is_ascii_uppercase()) => {
            Some(format!("{lang}-{region}"))
        }
        _ => Some(lang.to_owned()),
    }
}

/// Alle Wörterbücher in den Ordnern; je Sprache das erste gefundene.
pub fn find_dictionaries(dirs: &[PathBuf]) -> Vec<Dictionary> {
    let mut out: Vec<Dictionary> = Vec::new();
    for dir in dirs {
        let Ok(entries) = std::fs::read_dir(dir) else {
            continue;
        };
        let mut found: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|e| e == "dic"))
            .collect();
        found.sort();
        for dic in found {
            let aff = dic.with_extension("aff");
            let Some(lang) = dic.file_stem().and_then(|s| s.to_str()).and_then(lang_tag) else {
                continue;
            };
            if aff.is_file() && !out.iter().any(|d| d.lang == lang) {
                out.push(Dictionary { lang, aff, dic });
            }
        }
    }
    out.sort_by(|a, b| a.lang.cmp(&b.lang));
    out
}

struct Handle {
    ptr: *mut c_void,
    /// Wörterbuch in ISO-8859-1/-15 statt UTF-8.
    latin1: bool,
}

pub struct Hunspell {
    lib: Library,
    dictionaries: Vec<Dictionary>,
    open: HashMap<String, Handle>,
}

// SAFETY: Die Hunspell-Handles gehören allein diesem Wert und werden nur über `&mut self`
// benutzt, also nie von zwei Threads zugleich; Hunspell hat keinen Thread-gebundenen Zustand.
unsafe impl Send for Hunspell {}

/// Lässt sich `libhunspell` laden?
pub fn library_loads() -> bool {
    load_library().is_some()
}

fn load_library() -> Option<Library> {
    LIBRARIES.iter().find_map(|name| {
        // SAFETY: libhunspell hat keine Initialisierer mit Nebenwirkungen; wir laden eine
        // Systembibliothek unter ihrem bekannten Namen.
        unsafe { Library::new(name) }.ok()
    })
}

impl Hunspell {
    /// Lädt `libhunspell` und sucht die Wörterbücher; `None`, wenn eins von beiden fehlt.
    pub fn open() -> Option<Self> {
        Self::with_dirs(&search_dirs())
    }

    /// Wie [`Hunspell::open`], mit eigenen Wörterbuch-Ordnern (Tests).
    pub fn with_dirs(dirs: &[PathBuf]) -> Option<Self> {
        let dictionaries = find_dictionaries(dirs);
        if dictionaries.is_empty() {
            return None;
        }
        let lib = load_library()?;
        // Alle Symbole vorab prüfen, damit später nichts fehlt.
        for name in [
            &b"Hunspell_create\0"[..],
            b"Hunspell_destroy\0",
            b"Hunspell_spell\0",
            b"Hunspell_suggest\0",
            b"Hunspell_free_list\0",
            b"Hunspell_get_dic_encoding\0",
        ] {
            // SAFETY: nur Nachschlagen, kein Aufruf.
            unsafe { lib.get::<*const c_void>(name) }.ok()?;
        }
        Some(Self {
            lib,
            dictionaries,
            open: HashMap::new(),
        })
    }

    fn handle(&mut self, lang: &str) -> Option<&Handle> {
        if !self.open.contains_key(lang) {
            let d = self.dictionaries.iter().find(|d| d.lang == lang)?;
            let aff = CString::new(d.aff.as_os_str().as_bytes()).ok()?;
            let dic = CString::new(d.dic.as_os_str().as_bytes()).ok()?;
            // SAFETY: Symbol mit der Signatur aus hunspell.h; die Pfade sind gültige C-Strings,
            // die während des Aufrufs leben.
            let ptr = unsafe {
                let create = self.lib.get::<Create>(b"Hunspell_create\0").ok()?;
                create(aff.as_ptr(), dic.as_ptr())
            };
            if ptr.is_null() {
                return None;
            }
            // SAFETY: gültiges Handle; die Kodierung gehört Hunspell und lebt so lange wie das
            // Handle, wir kopieren sie sofort.
            let encoding = unsafe {
                let get = self
                    .lib
                    .get::<Encoding>(b"Hunspell_get_dic_encoding\0")
                    .ok()?;
                let raw = get(ptr);
                if raw.is_null() {
                    String::new()
                } else {
                    CStr::from_ptr(raw).to_string_lossy().to_uppercase()
                }
            };
            let latin1 = encoding.starts_with("ISO8859") || encoding.starts_with("ISO-8859");
            self.open.insert(lang.to_owned(), Handle { ptr, latin1 });
        }
        self.open.get(lang)
    }
}

/// Wort in die Kodierung des Wörterbuchs; `None`, wenn es darin nicht darstellbar ist.
fn encode(word: &str, latin1: bool) -> Option<CString> {
    if latin1 {
        let bytes: Option<Vec<u8>> = word
            .chars()
            .map(|c| u8::try_from(u32::from(c)).ok())
            .collect();
        CString::new(bytes?).ok()
    } else {
        CString::new(word).ok()
    }
}

fn decode(raw: &CStr, latin1: bool) -> String {
    if latin1 {
        raw.to_bytes().iter().map(|&b| char::from(b)).collect()
    } else {
        raw.to_string_lossy().into_owned()
    }
}

impl SpellChecker for Hunspell {
    fn languages(&self) -> Vec<String> {
        self.dictionaries.iter().map(|d| d.lang.clone()).collect()
    }

    fn check_word(&mut self, lang: &str, word: &str) -> bool {
        let Some(h) = self.handle(lang) else {
            return true;
        };
        let (ptr, latin1) = (h.ptr, h.latin1);
        let Some(word) = encode(word, latin1) else {
            return true;
        };
        // SAFETY: gültiges Handle aus `Hunspell_create`, gültiger C-String.
        unsafe {
            match self.lib.get::<Spell>(b"Hunspell_spell\0") {
                Ok(spell) => spell(ptr, word.as_ptr()) != 0,
                Err(_) => true,
            }
        }
    }

    fn suggest(&mut self, lang: &str, word: &str) -> Vec<String> {
        let Some(h) = self.handle(lang) else {
            return Vec::new();
        };
        let (ptr, latin1) = (h.ptr, h.latin1);
        let Some(word) = encode(word, latin1) else {
            return Vec::new();
        };
        let mut list: *mut *mut c_char = std::ptr::null_mut();
        // SAFETY: Hunspell legt die Liste an und gibt ihre Länge zurück; wir lesen genau so
        // viele Einträge und geben die Liste mit `Hunspell_free_list` wieder frei.
        unsafe {
            let (Ok(suggest), Ok(free)) = (
                self.lib.get::<Suggest>(b"Hunspell_suggest\0"),
                self.lib.get::<FreeList>(b"Hunspell_free_list\0"),
            ) else {
                return Vec::new();
            };
            let n = suggest(ptr, &mut list, word.as_ptr());
            let mut out = Vec::new();
            if !list.is_null() {
                for i in 0..usize::try_from(n).unwrap_or(0) {
                    let entry = *list.add(i);
                    if !entry.is_null() {
                        out.push(decode(CStr::from_ptr(entry), latin1));
                    }
                }
                free(ptr, &mut list, n);
            }
            out
        }
    }
}

impl Drop for Hunspell {
    fn drop(&mut self) {
        // SAFETY: jedes Handle stammt aus `Hunspell_create` und wird genau einmal freigegeben,
        // solange die Bibliothek noch geladen ist (`lib` fällt erst nach `drop`).
        unsafe {
            if let Ok(destroy) = self.lib.get::<Destroy>(b"Hunspell_destroy\0") {
                for (_, h) in self.open.drain() {
                    destroy(h.ptr);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn language_tags_from_file_names() {
        assert_eq!(lang_tag("de_DE").as_deref(), Some("de-DE"));
        assert_eq!(lang_tag("de_DE_frami").as_deref(), Some("de-DE"));
        assert_eq!(lang_tag("en_GB-large").as_deref(), Some("en-GB"));
        assert_eq!(lang_tag("de").as_deref(), Some("de"));
        assert_eq!(lang_tag("hyph_de_DE"), None);
        assert_eq!(lang_tag("README"), None);
    }

    #[test]
    fn dictionaries_need_aff_and_dic_first_one_wins() {
        let root = std::env::temp_dir().join(format!("franko-hunspell-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (a, b) = (root.join("a"), root.join("b"));
        std::fs::create_dir_all(&a).unwrap();
        std::fs::create_dir_all(&b).unwrap();
        for (dir, name) in [(&a, "de_DE"), (&b, "de_DE_frami"), (&b, "en_US")] {
            std::fs::write(dir.join(format!("{name}.dic")), "1\nx\n").unwrap();
            std::fs::write(dir.join(format!("{name}.aff")), "SET UTF-8\n").unwrap();
        }
        std::fs::write(b.join("fr_FR.dic"), "1\nx\n").unwrap();
        let found = find_dictionaries(&[a.clone(), b.clone()]);
        let langs: Vec<&str> = found.iter().map(|d| d.lang.as_str()).collect();
        assert_eq!(langs, ["de-DE", "en-US"]);
        assert_eq!(found[0].dic, a.join("de_DE.dic"));
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Mit der echten `libhunspell` (übersprungen, wenn sie fehlt) und einem kleinen Wörterbuch.
    #[test]
    fn finds_feher_and_suggests_fehler() {
        let dir = std::env::temp_dir().join(format!("franko-hunspell-de-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("de_DE.aff"),
            "SET UTF-8\nTRY esianrtolcdugmphbyfvkwzESIANRTOLCDUGMPHBYFVKWZäöüß\n",
        )
        .unwrap();
        std::fs::write(dir.join("de_DE.dic"), "4\nFehler\nGrüße\nMail\nText\n").unwrap();
        let Some(mut h) = Hunspell::with_dirs(std::slice::from_ref(&dir)) else {
            eprintln!("libhunspell fehlt – übersprungen");
            return;
        };
        assert_eq!(h.languages(), ["de-DE"]);
        assert!(h.check_word("de-DE", "Fehler"));
        assert!(h.check_word("de-DE", "Grüße"));
        assert!(!h.check_word("de-DE", "Feher"));
        assert!(h.suggest("de-DE", "Feher").iter().any(|s| s == "Fehler"));
        assert!(
            h.check_word("fr-FR", "nimporte"),
            "ohne Wörterbuch kein Fehler"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn latin1_encoding_round_trip() {
        let c = encode("Grüße", true).unwrap();
        assert_eq!(c.as_bytes(), b"Gr\xfc\xdfe");
        assert_eq!(decode(&c, true), "Grüße");
        assert!(encode("€uro", true).is_none(), "nicht darstellbar");
    }
}
