//! Spike M01: Hunspell-Wörterbücher unter Linux – `spellbook` (Rust, MPL-2.0) gegen die System-
//! `libhunspell`, zur Laufzeit per `libloading` geladen (nichts gebündelt, nichts gelinkt).
//!
//!     DICT=/pfad/de_DE cargo run --release -p spike-spell

use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::time::Instant;

const WORDS: &[&str] = &[
    "Haus", "Häuser", "Straße", "Rechnungsnummer", "Grüße", "freundlichen", "Angebotsanfrage",
    "Fehlr", "Tipfehler", "Bestellbestätigung", "Mailprogramm", "zusammengeschrieben", "Strasse",
    "E-Mail", "Wochenende", "Donaudampfschifffahrt", "Kundennummer", "Lieferadresse", "xqzt",
];

type Create = unsafe extern "C" fn(*const c_char, *const c_char) -> *mut c_void;
type Destroy = unsafe extern "C" fn(*mut c_void);
type Spell = unsafe extern "C" fn(*mut c_void, *const c_char) -> c_int;
type Suggest = unsafe extern "C" fn(*mut c_void, *mut *mut *mut c_char, *const c_char) -> c_int;
type FreeList = unsafe extern "C" fn(*mut c_void, *mut *mut *mut c_char, c_int);

fn rss_mib() -> f64 {
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|s| s.lines().find(|l| l.starts_with("VmRSS:")).and_then(|l| l.split_whitespace().nth(1)?.parse::<f64>().ok()))
        .map(|k| k / 1024.0)
        .unwrap_or(0.0)
}

fn main() {
    let base = std::env::var("DICT").expect("DICT=/pfad/zu/de_DE (ohne Endung)");
    let aff = format!("{base}.aff");
    let dic = format!("{base}.dic");

    // --- spellbook
    let rss0 = rss_mib();
    let t = Instant::now();
    let aff_s = std::fs::read_to_string(&aff).unwrap();
    let dic_s = std::fs::read_to_string(&dic).unwrap();
    let sb = spellbook::Dictionary::new(&aff_s, &dic_s).unwrap();
    let load = t.elapsed();
    let rss1 = rss_mib();
    let t = Instant::now();
    let mut sb_res = Vec::new();
    for _ in 0..100 {
        sb_res = WORDS.iter().map(|w| sb.check(w)).collect();
    }
    let check = t.elapsed() / (100 * WORDS.len() as u32);
    let t = Instant::now();
    let mut sugg = Vec::new();
    sb.suggest("Fehlr", &mut sugg);
    let sugg_t = t.elapsed();
    let mut sugg2 = Vec::new();
    sb.suggest("Tipfehler", &mut sugg2);
    println!("== spellbook 0.4.2");
    println!("Laden: {:.0} ms, +{:.0} MiB RSS", load.as_secs_f64() * 1000.0, rss1 - rss0);
    println!("Prüfen: {:.1} µs/Wort", check.as_secs_f64() * 1e6);
    println!("Vorschläge „Fehlr“ ({:.1} ms): {:?}", sugg_t.as_secs_f64() * 1000.0, sugg);
    println!("Vorschläge „Tipfehler“: {:?}", sugg2);

    // --- libhunspell zur Laufzeit
    println!("\n== libhunspell (System, libloading)");
    let lib = ["libhunspell-1.7.so.0", "libhunspell.so", "libhunspell-1.7.so"]
        .iter()
        .find_map(|n| unsafe { libloading::Library::new(n) }.ok());
    let Some(lib) = lib else {
        println!("libhunspell nicht gefunden – Prüfung bliebe aus");
        return;
    };
    unsafe {
        let create: libloading::Symbol<Create> = lib.get(b"Hunspell_create").unwrap();
        let destroy: libloading::Symbol<Destroy> = lib.get(b"Hunspell_destroy").unwrap();
        let spell: libloading::Symbol<Spell> = lib.get(b"Hunspell_spell").unwrap();
        let suggest: libloading::Symbol<Suggest> = lib.get(b"Hunspell_suggest").unwrap();
        let free_list: libloading::Symbol<FreeList> = lib.get(b"Hunspell_free_list").unwrap();
        let rss0 = rss_mib();
        let t = Instant::now();
        let (a, d) = (CString::new(aff).unwrap(), CString::new(dic).unwrap());
        let h = create(a.as_ptr(), d.as_ptr());
        let load = t.elapsed();
        let rss1 = rss_mib();
        let cw: Vec<CString> = WORDS.iter().map(|w| CString::new(*w).unwrap()).collect();
        let t = Instant::now();
        let mut hs_res = Vec::new();
        for _ in 0..100 {
            hs_res = cw.iter().map(|w| spell(h, w.as_ptr()) != 0).collect();
        }
        let check = t.elapsed() / (100 * WORDS.len() as u32);
        let sug = |word: &str| -> (Vec<String>, f64) {
            let w = CString::new(word).unwrap();
            let mut list: *mut *mut c_char = std::ptr::null_mut();
            let t = Instant::now();
            let n = suggest(h, &mut list, w.as_ptr());
            let ms = t.elapsed().as_secs_f64() * 1000.0;
            let out = (0..n as usize).map(|i| CStr::from_ptr(*list.add(i)).to_string_lossy().into_owned()).collect();
            free_list(h, &mut list, n);
            (out, ms)
        };
        let (s1, ms) = sug("Fehlr");
        let (s2, _) = sug("Tipfehler");
        println!("Laden: {:.0} ms, +{:.0} MiB RSS", load.as_secs_f64() * 1000.0, rss1 - rss0);
        println!("Prüfen: {:.1} µs/Wort", check.as_secs_f64() * 1e6);
        println!("Vorschläge „Fehlr“ ({ms:.1} ms): {s1:?}");
        println!("Vorschläge „Tipfehler“: {s2:?}");
        println!("\n== Ergebnisse je Wort (spellbook / hunspell)");
        for (i, w) in WORDS.iter().enumerate() {
            let mark = if sb_res[i] == hs_res[i] { "" } else { "  ← abweichend" };
            println!("{w:24} {:5} {:5}{mark}", sb_res[i], hs_res[i]);
        }
        destroy(h);
    }
}
