//! Anwenderhilfe (M14): Hilfe-Menü und F1 öffnen die passende Seite im Browser. Die Zuordnung
//! steht in [`page`]; ein Test prüft, dass jede Seite und jeder Anker im `site`-Quelltext existiert.

use franko_core::i18n::Lang;

use crate::ui::settings_window::Page;

/// Adresse der Anwenderhilfe (`site` in `site/astro.config.mjs`).
pub const SITE: &str = "https://franko-mail.org/";

/// Quellcode und Fehlerberichte.
pub const SOURCE: &str = "https://github.com/rellit/franko";
pub const ISSUES: &str = "https://github.com/rellit/franko/issues";

/// Wofür Hilfe gesucht wird.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Topic {
    /// Hauptfenster.
    Interface,
    /// Eine Seite der Einstellungen.
    Settings(Page),
    /// Verfassen-Fenster.
    Compose,
    /// Mail im eigenen Fenster.
    Reading,
    /// Konto hinzufügen.
    Account,
    /// Passwortabfrage, Anmeldung.
    SignIn,
    /// Über Franko, Lizenzen.
    About,
    /// Liste aller Tastenkürzel.
    Shortcuts,
}

/// Seite (Pfad mit Anker) auf Deutsch und Englisch, relativ zur Startseite.
pub fn page(topic: Topic) -> (&'static str, &'static str) {
    match topic {
        Topic::Interface => (
            "erste-schritte/oberflaeche/",
            "en/erste-schritte/oberflaeche/",
        ),
        Topic::Compose => ("schreiben/verfassen/", "en/schreiben/verfassen/"),
        Topic::Reading => ("lesen/mails-lesen/", "en/lesen/mails-lesen/"),
        Topic::Account => (
            "erste-schritte/konto-einrichten/",
            "en/erste-schritte/konto-einrichten/",
        ),
        Topic::SignIn => (
            "sicherheit/anmeldung-und-zertifikate/",
            "en/sicherheit/anmeldung-und-zertifikate/",
        ),
        Topic::About => ("ueber/lizenzen/", "en/ueber/lizenzen/"),
        Topic::Shortcuts => ("referenz/tastenkuerzel/", "en/referenz/tastenkuerzel/"),
        Topic::Settings(page) => match page {
            Page::General => (
                "referenz/einstellungen/#allgemein",
                "en/referenz/einstellungen/#general",
            ),
            Page::Appearance => (
                "referenz/einstellungen/#darstellung",
                "en/referenz/einstellungen/#appearance",
            ),
            Page::Reading => (
                "referenz/einstellungen/#lesen",
                "en/referenz/einstellungen/#reading",
            ),
            Page::Writing => (
                "referenz/einstellungen/#schreiben",
                "en/referenz/einstellungen/#writing",
            ),
            Page::Signatures => (
                "schreiben/identitaeten-und-signaturen/",
                "en/schreiben/identitaeten-und-signaturen/",
            ),
            Page::Contacts => ("schreiben/kontakte/", "en/schreiben/kontakte/"),
            Page::Keys => (
                "sicherheit/schluessel-verwalten/",
                "en/sicherheit/schluessel-verwalten/",
            ),
            Page::Toolbar => (
                "ordnen/verschiebe-knoepfe/",
                "en/ordnen/verschiebe-knoepfe/",
            ),
            Page::Advanced => (
                "referenz/einstellungen/#erweitert",
                "en/referenz/einstellungen/#advanced",
            ),
            Page::Account(_) => (
                "referenz/einstellungen/#konten",
                "en/referenz/einstellungen/#accounts",
            ),
            Page::Folders(_) => ("ordnen/sonderordner/", "en/ordnen/sonderordner/"),
            Page::Shortcuts => ("referenz/tastenkuerzel/", "en/referenz/tastenkuerzel/"),
        },
    }
}

/// Vollständige Adresse in der Sprache der Oberfläche.
pub fn url(topic: Topic, lang: Lang) -> String {
    let (de, en) = page(topic);
    match lang {
        Lang::De => format!("{SITE}{de}"),
        Lang::En => format!("{SITE}{en}"),
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    /// Anker wie Starlight (github-slugger): klein, nur Buchstaben, Ziffern, `-`, `_`, Leerzeichen
    /// werden zu `-`.
    fn slug(heading: &str) -> String {
        heading
            .to_lowercase()
            .chars()
            .filter(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | ' '))
            .map(|c| if c == ' ' { '-' } else { c })
            .collect()
    }

    fn all_topics() -> Vec<Topic> {
        let mut out = vec![
            Topic::Interface,
            Topic::Compose,
            Topic::Reading,
            Topic::Account,
            Topic::SignIn,
            Topic::About,
            Topic::Shortcuts,
        ];
        out.extend(Page::FIXED.iter().map(|p| Topic::Settings(*p)));
        out.push(Topic::Settings(Page::Account(0)));
        out.push(Topic::Settings(Page::Folders(0)));
        out
    }

    #[test]
    fn slugs_like_starlight() {
        assert_eq!(slug("Schlüssel & Zertifikate"), "schlüssel--zertifikate");
        assert_eq!(slug("Keys & certificates"), "keys--certificates");
        assert_eq!(slug("Allgemein"), "allgemein");
    }

    #[test]
    fn every_help_target_exists_in_the_site() {
        let docs =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../site/src/content/docs");
        for topic in all_topics() {
            let (de, en) = page(topic);
            for target in [de, en] {
                let (path, anchor) = target.split_once('#').unwrap_or((target, ""));
                let file = docs.join(format!("{}.md", path.trim_end_matches('/')));
                let text = std::fs::read_to_string(&file)
                    .unwrap_or_else(|e| panic!("{topic:?}: {} fehlt ({e})", file.display()));
                if !anchor.is_empty() {
                    let found = text
                        .lines()
                        .filter(|l| l.starts_with('#'))
                        .filter_map(|l| l.trim_start_matches('#').strip_prefix(' '))
                        .any(|h| slug(h.trim()) == anchor);
                    assert!(
                        found,
                        "{topic:?}: Anker #{anchor} fehlt in {}",
                        file.display()
                    );
                }
            }
        }
    }

    #[test]
    fn urls_follow_the_language() {
        assert_eq!(
            url(Topic::Settings(Page::General), Lang::De),
            "https://franko-mail.org/referenz/einstellungen/#allgemein"
        );
        assert_eq!(
            url(Topic::Interface, Lang::En),
            "https://franko-mail.org/en/erste-schritte/oberflaeche/"
        );
    }
}
