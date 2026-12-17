//! Build-Informationen für den About-Dialog: Commit und Build-Datum.
//!
//! `FRANKO_COMMIT` und `SOURCE_DATE_EPOCH` aus der Umgebung haben Vorrang (reproduzierbare
//! Builds, Pakete ohne Git); sonst fragt das Skript `git`. Ohne beides steht „unknown“ da.

use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

fn main() {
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
