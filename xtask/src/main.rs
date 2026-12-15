//! Hilfsaufgaben für Franko: `cargo xtask <aufgabe>`.
//!
//! - `licenses` – erzeugt `target/licenses.html` mit `cargo about` (Lizenzliste für den
//!   About-Dialog) und prüft vorher die Lizenz-Policy mit `cargo deny`.

use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context as _, bail};

fn main() -> anyhow::Result<()> {
    let task = std::env::args().nth(1).unwrap_or_default();
    match task.as_str() {
        "licenses" => licenses(),
        _ => {
            eprintln!("Aufgaben:\n  licenses   Lizenzliste nach target/licenses.html erzeugen");
            bail!("unbekannte Aufgabe „{task}“")
        }
    }
}

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."))
}

fn run(cmd: &mut Command) -> anyhow::Result<()> {
    let status = cmd
        .status()
        .with_context(|| format!("{cmd:?} starten (installiert?)"))?;
    if !status.success() {
        bail!("{cmd:?} fehlgeschlagen: {status}");
    }
    Ok(())
}

fn licenses() -> anyhow::Result<()> {
    let root = workspace_root();
    run(Command::new("cargo")
        .args(["deny", "check", "licenses"])
        .current_dir(&root))?;
    run(Command::new("cargo")
        .args([
            "about",
            "generate",
            "about.hbs",
            "-o",
            "target/licenses.html",
        ])
        .current_dir(&root))?;
    println!("{}", root.join("target/licenses.html").display());
    Ok(())
}
