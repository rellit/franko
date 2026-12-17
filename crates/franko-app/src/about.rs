//! Daten des About-Dialogs (M14): Build-Informationen, Diagnose und die eingebettete Liste der
//! Drittanbieter-Komponenten (`assets/licenses.json`, erzeugt mit `cargo xtask licenses` aus
//! `cargo about`) samt Schrift (Inter, OFL-1.1) und Icons (Lucide, ISC).

use std::collections::BTreeMap;
use std::sync::OnceLock;

use serde::Deserialize;

/// Version, Commit, Build-Datum und Meilenstein-Tag.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const COMMIT: &str = env!("FRANKO_COMMIT");
pub const BUILD_DATE: &str = env!("FRANKO_BUILD_DATE");
pub const BUILD_TAG: Option<&str> = option_env!("FRANKO_BUILD_TAG");

/// Betriebssystem und Architektur, z. B. „Linux x86_64“.
pub fn platform() -> String {
    let os = match std::env::consts::OS {
        "linux" => "Linux",
        "windows" => "Windows",
        "macos" => "macOS",
        other => other,
    };
    format!("{os} {}", std::env::consts::ARCH)
}

/// Text für „Diagnose kopieren“: Version, Commit, Plattform, Grafik. Keine persönlichen Daten;
/// englisch, weil er in Fehlerberichte geht.
pub fn diagnostics(graphics: Option<&str>, system: Option<&str>) -> String {
    let mut out = format!("Franko {VERSION}");
    if let Some(tag) = BUILD_TAG {
        out.push_str(&format!(" ({tag})"));
    }
    out.push_str(&format!(
        "\nCommit: {COMMIT}\nBuild: {BUILD_DATE}\nPlatform: {}",
        platform()
    ));
    if let Some(system) = system {
        out.push_str(&format!("\nSystem: {system}"));
    }
    out.push_str(&format!("\nGraphics: {}", graphics.unwrap_or("unknown")));
    out
}

/// Eine Komponente mit Lizenz.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Component {
    pub name: String,
    pub version: String,
    /// SPDX-Ausdruck, z. B. `MIT OR Apache-2.0`.
    pub license: String,
    #[serde(default)]
    pub repository: Option<String>,
    /// Indizes in [`Licenses::texts`].
    pub texts: Vec<usize>,
    /// Zusatz hinter dem Namen (deutsch, über `tr`), z. B. „Schrift“.
    #[serde(skip)]
    pub note: Option<&'static str>,
}

impl Component {
    /// Name wie in der Liste, z. B. „Inter (Schrift)“.
    pub fn label(&self) -> String {
        match self.note {
            Some(note) => format!("{} ({})", self.name, franko_core::i18n::tr(note)),
            None => self.name.clone(),
        }
    }
}

/// Ein Lizenztext.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct LicenseText {
    /// SPDX-Kennung.
    pub id: String,
    pub name: String,
    pub text: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct Licenses {
    #[serde(rename = "crates")]
    pub components: Vec<Component>,
    pub texts: Vec<LicenseText>,
}

const EMBEDDED: &str = include_str!("../assets/licenses.json");
const INTER: &str = include_str!("../assets/fonts/OFL-Inter.txt");
const LUCIDE: &str = include_str!("../assets/icons/LICENSE-Lucide.txt");

impl Licenses {
    /// Die eingebettete Liste samt Schrift und Icons, nach Namen sortiert.
    pub fn embedded() -> &'static Licenses {
        static LIST: OnceLock<Licenses> = OnceLock::new();
        LIST.get_or_init(|| {
            let mut list = Self::parse(EMBEDDED).unwrap_or_else(|e| {
                tracing::error!(error = %e, "Lizenzliste nicht lesbar");
                Licenses::default()
            });
            list.add_extra(
                ("Inter", "Schrift"),
                "4.001",
                ("OFL-1.1", "SIL Open Font License 1.1"),
                INTER,
                "https://github.com/rsms/inter",
            );
            list.add_extra(
                ("Lucide", "Icons"),
                "1.92.0",
                ("ISC", "ISC License"),
                LUCIDE,
                "https://github.com/lucide-icons/lucide",
            );
            list.components
                .sort_by_key(|c| (c.name.to_lowercase(), c.version.clone()));
            list
        })
    }

    pub fn parse(json: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str(json)
    }

    fn add_extra(
        &mut self,
        (name, note): (&str, &'static str),
        version: &str,
        (id, license_name): (&str, &str),
        text: &str,
        repository: &str,
    ) {
        self.texts.push(LicenseText {
            id: id.to_owned(),
            name: license_name.to_owned(),
            text: text.to_owned(),
        });
        self.components.push(Component {
            name: name.to_owned(),
            version: version.to_owned(),
            license: id.to_owned(),
            repository: Some(repository.to_owned()),
            texts: vec![self.texts.len() - 1],
            note: Some(note),
        });
    }

    /// Lizenzen (SPDX-Kennungen), unter denen Franko eine Komponente nutzt – die von
    /// `cargo about` gewählten Texte, nicht jede Alternative eines `OR`-Ausdrucks.
    pub fn used(&self, component: &Component) -> impl Iterator<Item = &str> {
        let mut ids: Vec<&str> = component
            .texts
            .iter()
            .filter_map(|t| self.texts.get(*t))
            .map(|t| t.id.as_str())
            .collect();
        ids.dedup();
        ids.into_iter()
    }

    /// Zusammenfassung: wie viele Komponenten Franko unter welcher Lizenz nutzt, häufigste
    /// zuerst.
    pub fn summary(&self) -> Vec<(String, usize)> {
        let mut counts: BTreeMap<String, usize> = BTreeMap::new();
        for c in &self.components {
            for id in self.used(c) {
                *counts.entry(id.to_owned()).or_default() += 1;
            }
        }
        let mut out: Vec<_> = counts.into_iter().collect();
        out.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        out
    }

    /// Komponenten (Indizes), deren Name `query` enthält und die Franko unter `license` nutzt.
    pub fn filter(&self, query: &str, license: Option<&str>) -> Vec<usize> {
        let query = query.trim().to_lowercase();
        self.components
            .iter()
            .enumerate()
            .filter(|(_, c)| query.is_empty() || c.label().to_lowercase().contains(&query))
            .filter(|(_, c)| license.is_none_or(|l| self.used(c).any(|id| id == l)))
            .map(|(i, _)| i)
            .collect()
    }
}

/// Lizenztext für die Anzeige: Zeilen eines Absatzes zusammengefügt, damit der Text mit der
/// Fensterbreite umbricht. Absätze (Leerzeilen), Aufzählungen und Einrückungswechsel bleiben.
pub fn reflow(text: &str) -> String {
    fn indent(line: &str) -> usize {
        line.len() - line.trim_start().len()
    }
    fn starts_item(line: &str) -> bool {
        let t = line.trim_start();
        let marker = t.split_whitespace().next().unwrap_or_default();
        marker.starts_with('(') && marker.ends_with(')') && marker.len() <= 5
            || marker.len() <= 4
                && marker.ends_with(['.', ')'])
                && marker[..marker.len() - 1]
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric())
            || matches!(marker, "-" | "*" | "•")
    }
    let mut out = String::with_capacity(text.len());
    let mut current_indent: Option<usize> = None;
    for line in text.lines() {
        let line = line.trim_end();
        if line.is_empty() {
            out.push_str("\n\n");
            current_indent = None;
            continue;
        }
        match current_indent {
            Some(i) if indent(line) == i && !starts_item(line) => {
                out.push(' ');
                out.push_str(line.trim_start());
            }
            Some(_) => {
                out.push('\n');
                out.push_str(line);
                current_indent = Some(indent(line));
            }
            None => {
                out.push_str(line);
                current_indent = Some(indent(line));
            }
        }
    }
    // Mehr als eine Leerzeile hintereinander zusammenfassen.
    while out.contains("\n\n\n") {
        out = out.replace("\n\n\n", "\n\n");
    }
    out.trim().to_owned()
}

/// Einzelne SPDX-Kennungen eines Ausdrucks (`MIT OR Apache-2.0` → `MIT`, `Apache-2.0`).
pub fn license_ids(expression: &str) -> impl Iterator<Item = String> + '_ {
    expression
        .split(|c: char| c.is_whitespace() || c == '(' || c == ')' || c == '/')
        .filter(|t| !t.is_empty() && !matches!(*t, "OR" | "AND" | "WITH"))
        .filter(|t| !t.ends_with("-exception"))
        .map(str::to_owned)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn build_info_is_there() {
        assert!(!COMMIT.is_empty());
        assert_eq!(BUILD_DATE.len(), 10, "{BUILD_DATE}");
        let d = diagnostics(Some("Vulkan"), None);
        assert!(d.contains(VERSION) && d.contains(COMMIT));
        assert!(d.contains(&platform()) && d.contains("Vulkan"));
    }

    #[test]
    fn license_texts_reflow_into_paragraphs() {
        let mit = "Permission is hereby granted, free of charge, to any person obtaining a copy\nof this software.\n\nTHE SOFTWARE IS PROVIDED\n\"AS IS\".";
        assert_eq!(
            reflow(mit),
            "Permission is hereby granted, free of charge, to any person obtaining a copy of this software.\n\nTHE SOFTWARE IS PROVIDED \"AS IS\"."
        );
        let bsd = "conditions are met:\n\n1. Redistributions of source code must retain the\n   above copyright notice.\n2. Redistributions in binary form";
        assert_eq!(
            reflow(bsd),
            "conditions are met:\n\n1. Redistributions of source code must retain the\n   above copyright notice.\n2. Redistributions in binary form"
        );
        let apache = "      (a) You must give\n      any other recipients\n\n      (b) You must";
        assert_eq!(
            reflow(apache),
            "(a) You must give any other recipients\n\n      (b) You must"
        );
    }

    #[test]
    fn license_ids_split_expressions() {
        assert_eq!(
            license_ids("(MIT OR Apache-2.0) AND Unicode-3.0").collect::<Vec<_>>(),
            ["MIT", "Apache-2.0", "Unicode-3.0"]
        );
        assert_eq!(
            license_ids("Apache-2.0 WITH LLVM-exception OR MIT").collect::<Vec<_>>(),
            ["Apache-2.0", "MIT"]
        );
    }

    #[test]
    fn every_component_has_a_license_and_its_text() {
        let list = Licenses::embedded();
        assert!(list.components.len() > 100);
        for c in &list.components {
            assert!(!c.license.is_empty(), "{} ohne Lizenz", c.name);
            assert!(!c.texts.is_empty(), "{} ohne Lizenztext", c.name);
            for t in &c.texts {
                assert!(!list.texts[*t].text.trim().is_empty(), "{}", c.name);
            }
        }
        for extra in ["Inter", "Lucide", "iced"] {
            assert!(list.components.iter().any(|c| c.name == extra), "{extra}");
        }
        // Zusammenfassung zählt jede Komponente mindestens einmal, und nur genutzte Lizenzen:
        // keine GPL, auch wenn ein `OR`-Ausdruck sie als Alternative nennt.
        let summary = list.summary();
        let total: usize = summary.iter().map(|(_, n)| n).sum();
        assert!(total >= list.components.len());
        assert!(
            summary.iter().all(|(id, _)| !id.contains("GPL")),
            "{summary:?}"
        );
        assert_eq!(list.filter("iced_wgpu", None).len(), 1);
        assert!(
            list.filter("", Some("OFL-1.1"))
                .iter()
                .any(|i| list.components[*i].name == "Inter")
        );
    }

    /// Abgleich mit `Cargo.lock`: Jede Laufzeit-Abhängigkeit von Franko steht in der Liste.
    /// Prüft nur Pakete aus crates.io, die `cargo about` für die Zielplattformen meldet – also
    /// die in der Liste; umgekehrt muss jedes Paket der Liste im Lockfile stehen (veraltete Liste).
    #[test]
    fn list_matches_the_lockfile() {
        let lock = std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../Cargo.lock"),
        )
        .unwrap();
        let mut locked = std::collections::HashSet::new();
        let mut name = None;
        for line in lock.lines() {
            if let Some(n) = line.strip_prefix("name = \"") {
                name = Some(n.trim_end_matches('"').to_owned());
            } else if let (Some(v), Some(n)) = (line.strip_prefix("version = \""), name.take()) {
                locked.insert((n, v.trim_end_matches('"').to_owned()));
            }
        }
        let list = Licenses::parse(EMBEDDED).unwrap();
        for c in &list.components {
            assert!(
                locked.contains(&(c.name.clone(), c.version.clone())),
                "{} {} steht in der Lizenzliste, aber nicht in Cargo.lock – `cargo xtask licenses` ausführen",
                c.name,
                c.version
            );
        }
    }
}
