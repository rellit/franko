//! Hilfsaufgaben für Franko: `cargo xtask <aufgabe>`.
//!
//! - `licenses` – prüft die Lizenz-Policy mit `cargo deny`, erzeugt `target/licenses.html` und
//!   die eingebettete Liste `crates/franko-app/assets/licenses.json` (About-Dialog) mit
//!   `cargo about`.
//! - `licenses --check` – wie oben, schlägt aber fehl, wenn die eingebettete Liste veraltet ist
//!   (CI).
//! - `release <name>` – baut Franko im Release-Profil und legt die Binary als
//!   `releases/<name>` ab (lokale Meilenstein-Releases, z. B. `franko-M14`).
//! - `icons` – rechnet die Programmsymbole der Pakete (`packaging/icons/`: PNG für Linux,
//!   `.ico` für Windows, `.icns` für macOS) aus dem Logo `docs/design/logo.svg`.

mod icons;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context as _, bail};
use serde_json::{Value, json};

/// Eingebettete Lizenzliste des About-Dialogs.
const EMBEDDED: &str = "crates/franko-app/assets/licenses.json";

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let task = args.first().cloned().unwrap_or_default();
    match task.as_str() {
        "licenses" => licenses(args.iter().any(|a| a == "--check")),
        "release" => match args.get(1) {
            Some(name) => release(name),
            None => bail!("Name fehlt: cargo xtask release franko-M14"),
        },
        "icons" => icons::icons(&workspace_root()),
        _ => {
            eprintln!(
                "Aufgaben:\n  licenses [--check]   Lizenzliste erzeugen (target/licenses.html, {EMBEDDED})\n  release <name>       Release bauen, Binary nach releases/<name>\n  icons                Programmsymbole aus {} nach {}/",
                icons::LOGO,
                icons::OUT
            );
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

/// Lokales Release: `cargo build --release`, Binary nach `releases/<name>` (unter Windows mit
/// `.exe`). Der Name landet als `FRANKO_BUILD_TAG` im About-Dialog.
fn release(name: &str) -> anyhow::Result<()> {
    if name.is_empty() || name.contains(['/', '\\']) {
        bail!("ungültiger Name „{name}“");
    }
    let root = workspace_root();
    run(Command::new("cargo")
        .args(["build", "--release", "-p", "franko-app", "--locked"])
        .env("FRANKO_BUILD_TAG", name)
        .current_dir(&root))?;
    let exe = format!("franko{}", std::env::consts::EXE_SUFFIX);
    let target = std::env::var_os("CARGO_TARGET_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| root.join("target"));
    let built = target.join("release").join(&exe);
    let dir = root.join("releases");
    std::fs::create_dir_all(&dir).context("releases/ anlegen")?;
    let saved = dir.join(format!("{name}{}", std::env::consts::EXE_SUFFIX));
    std::fs::copy(&built, &saved)
        .with_context(|| format!("{} nach {} kopieren", built.display(), saved.display()))?;
    println!("Gesichert: {}", saved.display());
    Ok(())
}

fn licenses(check: bool) -> anyhow::Result<()> {
    let root = workspace_root();
    run(Command::new("cargo")
        .args(["deny", "check", "licenses"])
        .current_dir(&root))?;
    std::fs::create_dir_all(root.join("target")).context("target/ anlegen")?;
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

    // Rohdaten nur für die Binary `franko` (ohne Test-Abhängigkeiten, siehe about.toml).
    let raw = root.join("target/licenses-raw.json");
    run(Command::new("cargo")
        // Ohne Netz (ClearlyDefined), damit lokal und in CI dasselbe herauskommt.
        .args(["about", "generate", "--offline", "--format", "json", "-m"])
        .arg("crates/franko-app/Cargo.toml")
        .arg("-o")
        .arg(&raw)
        .current_dir(&root))?;
    let text = std::fs::read_to_string(&raw).context("Rohdaten von cargo about lesen")?;
    let compact = compact(&serde_json::from_str(&text)?)?;
    let target = root.join(EMBEDDED);
    if check {
        let current = std::fs::read_to_string(&target).unwrap_or_default();
        if current != compact {
            bail!("{EMBEDDED} ist veraltet – `cargo xtask licenses` ausführen und einchecken");
        }
        println!("{EMBEDDED} ist aktuell");
    } else {
        std::fs::write(&target, compact).with_context(|| format!("{EMBEDDED} schreiben"))?;
        println!("{}", target.display());
    }
    Ok(())
}

fn text_of<'a>(v: &'a Value, key: &str) -> &'a str {
    v[key].as_str().unwrap_or_default()
}

/// Verdichtet die Ausgabe von `cargo about --format json`: Komponenten (Name, Version,
/// SPDX-Ausdruck, Quelle) mit Verweisen auf die Lizenztexte, jeder Text nur einmal.
fn compact(raw: &Value) -> anyhow::Result<String> {
    let licenses = raw["licenses"].as_array().context("Feld licenses fehlt")?;
    let mut texts: Vec<Value> = Vec::new();
    let mut index: BTreeMap<(String, String), usize> = BTreeMap::new();
    // Komponente (Name, Version) → Indizes ihrer Texte.
    let mut used: BTreeMap<(String, String), Vec<usize>> = BTreeMap::new();
    for license in licenses {
        let id = text_of(license, "id").to_owned();
        let body = text_of(license, "text").to_owned();
        let at = *index.entry((id.clone(), body.clone())).or_insert_with(|| {
            texts.push(json!({
                "id": id,
                "name": text_of(license, "name"),
                "text": body,
            }));
            texts.len() - 1
        });
        for user in license["used_by"].as_array().into_iter().flatten() {
            let krate = &user["crate"];
            let key = (
                text_of(krate, "name").to_owned(),
                text_of(krate, "version").to_owned(),
            );
            let list = used.entry(key).or_default();
            if !list.contains(&at) {
                list.push(at);
            }
        }
    }
    let mut crates: Vec<Value> = Vec::new();
    let mut seen = BTreeSet::new();
    for entry in raw["crates"].as_array().into_iter().flatten() {
        let package = &entry["package"];
        let name = text_of(package, "name").to_owned();
        let version = text_of(package, "version").to_owned();
        // Eigene Crates stehen nicht in der Drittanbieterliste.
        if name.starts_with("franko") || name == "xtask" {
            continue;
        }
        if !seen.insert((name.clone(), version.clone())) {
            continue;
        }
        let license = package["license"]
            .as_str()
            .or_else(|| entry["license"].as_str())
            .unwrap_or_default();
        let texts = used
            .get(&(name.clone(), version.clone()))
            .cloned()
            .unwrap_or_default();
        crates.push(json!({
            "name": name,
            "version": version,
            "license": license,
            "repository": text_of(package, "repository"),
            "texts": texts,
        }));
    }
    crates.sort_by_key(|v| {
        (
            text_of(v, "name").to_lowercase(),
            text_of(v, "version").to_owned(),
        )
    });
    let out = json!({ "crates": crates, "texts": texts });
    Ok(serde_json::to_string(&out)? + "\n")
}
