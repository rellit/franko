//! Build-Informationen für den About-Dialog: Commit und Build-Datum.
//!
//! `FRANKO_COMMIT` und `SOURCE_DATE_EPOCH` aus der Umgebung haben Vorrang (reproduzierbare
//! Builds, Pakete ohne Git); sonst fragt das Skript `git`. Ohne beides steht „unknown“ da.
//!
//! Unter Windows bindet das Skript außerdem das Programmsymbol `packaging/icons/franko.ico` in
//! `franko.exe` ein (Explorer, Taskleiste, Startmenü): als kompilierte Ressourcendatei (`.res`),
//! wie sie `rc.exe` für `1 ICON "franko.ico"` schreibt. `link.exe` und `lld-link` lesen `.res`
//! selbst – kein Ressourcen-Compiler, keine Build-Abhängigkeit (Weg wie in Strax). Builds für
//! `windows-gnu` bekommen kein Symbol (GNU ld bräuchte ein COFF-Objekt von windres).

use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

fn main() {
    if let Err(e) = embed_icon() {
        panic!("Programmsymbol: {e}");
    }
    println!("cargo:rerun-if-env-changed=FRANKO_COMMIT");
    println!("cargo:rerun-if-env-changed=SOURCE_DATE_EPOCH");
    println!("cargo:rerun-if-env-changed=FRANKO_BUILD_TAG");
    watch_git_head();

    let commit = std::env::var("FRANKO_COMMIT")
        .ok()
        .filter(|c| !c.is_empty())
        .or_else(|| git(&["rev-parse", "--short=7", "HEAD"]))
        .unwrap_or_else(|| "unknown".to_owned());
    let epoch = std::env::var("SOURCE_DATE_EPOCH")
        .ok()
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or_else(|| {
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0)
        });
    let (y, m, d) = civil_from_days((epoch / 86_400) as i64);
    println!("cargo:rustc-env=FRANKO_COMMIT={commit}");
    println!("cargo:rustc-env=FRANKO_BUILD_DATE={y:04}-{m:02}-{d:02}");
}

fn git(args: &[&str]) -> Option<String> {
    let out = Command::new("git").args(args).output().ok()?;
    if !out.status.success() {
        return None;
    }
    let s = String::from_utf8(out.stdout).ok()?.trim().to_owned();
    (!s.is_empty()).then_some(s)
}

/// Neu bauen, wenn sich der Commit ändert (HEAD und der Zweig, auf den er zeigt).
fn watch_git_head() {
    let Some(dir) = git(&["rev-parse", "--git-dir"]) else {
        return;
    };
    let dir = std::path::PathBuf::from(dir);
    let head = dir.join("HEAD");
    println!("cargo:rerun-if-changed={}", head.display());
    if let Ok(text) = std::fs::read_to_string(&head)
        && let Some(reference) = text.trim().strip_prefix("ref: ")
    {
        let common = git(&["rev-parse", "--git-common-dir"])
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| dir.clone());
        println!(
            "cargo:rerun-if-changed={}",
            common.join(reference).display()
        );
        println!(
            "cargo:rerun-if-changed={}",
            common.join("packed-refs").display()
        );
    }
}

/// Tage seit 1970-01-01 → (Jahr, Monat, Tag), nach Howard Hinnant.
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

// ------------------------------------------------------------------------------------------------
// Programmsymbol (Windows)

/// Ressourcen-ID der Symbolgruppe.
const ICON_ID: u16 = 1;
/// Ressourcentypen (winuser.h).
const RT_ICON: u16 = 3;
const RT_GROUP_ICON: u16 = 14;
/// Speicher-Flags wie von rc.exe (verschiebbar, verwerfbar; die Gruppe zusätzlich „pure“).
/// Windows wertet sie nicht aus.
const ICON_FLAGS: u16 = 0x1010;
const GROUP_FLAGS: u16 = 0x1030;
/// Englisch (USA), Vorgabe von rc.exe.
const LANGUAGE: u16 = 0x0409;

fn embed_icon() -> Result<(), String> {
    let manifest = std::path::PathBuf::from(
        std::env::var_os("CARGO_MANIFEST_DIR").ok_or("CARGO_MANIFEST_DIR fehlt")?,
    );
    let icon = manifest.join("../../packaging/icons/franko.ico");
    println!("cargo:rerun-if-changed={}", icon.display());
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return Ok(());
    }
    let ico = std::fs::read(&icon).map_err(|e| format!("{}: {e}", icon.display()))?;
    let res = std::path::PathBuf::from(std::env::var_os("OUT_DIR").ok_or("OUT_DIR fehlt")?)
        .join("franko.res");
    std::fs::write(&res, resource_file(&ico)?).map_err(|e| e.to_string())?;
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        println!("cargo:rustc-link-arg-bins={}", res.display());
    }
    Ok(())
}

/// `.res`-Datei mit jedem Bild der `.ico`-Datei als Symbol (IDs 1, 2, …) und der Symbolgruppe
/// `ICON_ID`, die sie aufzählt.
fn resource_file(ico: &[u8]) -> Result<Vec<u8>, String> {
    let field = |offset: usize, len: usize| {
        ico.get(offset..offset + len)
            .ok_or_else(|| format!("franko.ico endet vor Byte {}", offset + len))
    };
    let number = |offset: usize, len: usize| -> Result<usize, String> {
        Ok(field(offset, len)?
            .iter()
            .rev()
            .fold(0, |value, &byte| value << 8 | usize::from(byte)))
    };
    if number(0, 2)? != 0 || number(2, 2)? != 1 {
        return Err("franko.ico ist keine Symboldatei".into());
    }
    let count = number(4, 2)?;
    // Eine .res-Datei beginnt mit einem leeren Eintrag.
    let mut res = entry(0, 0, 0, 0, &[]);
    let mut group = [0u16, 1, count as u16].map(u16::to_le_bytes).concat();
    for index in 0..count {
        let directory = 6 + 16 * index;
        let id = (index + 1) as u16;
        let image = field(number(directory + 12, 4)?, number(directory + 8, 4)?)?;
        res.extend(entry(RT_ICON, id, ICON_FLAGS, LANGUAGE, image));
        // Eintrag der Gruppe: der Verzeichniseintrag der .ico-Datei, mit der Ressourcen-ID statt
        // des Datei-Offsets.
        group.extend(field(directory, 12)?);
        group.extend(id.to_le_bytes());
    }
    res.extend(entry(RT_GROUP_ICON, ICON_ID, GROUP_FLAGS, LANGUAGE, &group));
    Ok(res)
}

/// Eine Ressource: 32 Byte Kopf mit numerischem Typ und Namen, dann die Daten, auf 4 Byte
/// aufgefüllt.
fn entry(kind: u16, name: u16, flags: u16, language: u16, data: &[u8]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(32 + data.len() + 3);
    bytes.extend((data.len() as u32).to_le_bytes());
    bytes.extend(32u32.to_le_bytes());
    for half in [0xFFFF, kind, 0xFFFF, name] {
        bytes.extend(half.to_le_bytes());
    }
    // Datenversion, dann Flags und Sprache, dann Version und Merkmale.
    bytes.extend(0u32.to_le_bytes());
    bytes.extend(flags.to_le_bytes());
    bytes.extend(language.to_le_bytes());
    bytes.extend([0; 8]);
    bytes.extend(data);
    bytes.resize(bytes.len().next_multiple_of(4), 0);
    bytes
}
