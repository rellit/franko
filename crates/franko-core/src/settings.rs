//! Einstellungsdatei (`settings.toml`) als Datenmodell.
//!
//! Die Datei trägt ein Versionsfeld, damit spätere Versionen alte Dateien migrieren können.
//! Lesen und Schreiben der Datei übernimmt `franko-app`; hier stehen nur Modell, Defaults und
//! (De-)Serialisierung.

use serde::{Deserialize, Serialize};

/// Aktuelle Version des Dateiformats.
pub const SETTINGS_VERSION: u32 = 1;

/// Fehler beim Lesen oder Schreiben der Einstellungen.
#[derive(Debug, thiserror::Error)]
pub enum SettingsError {
    #[error("Einstellungsdatei ist kein gültiges TOML: {0}")]
    Parse(#[from] toml::de::Error),
    #[error("Einstellungen lassen sich nicht als TOML schreiben: {0}")]
    Serialize(#[from] toml::ser::Error),
    #[error(
        "Einstellungsdatei hat Version {found}, diese Franko-Version kennt nur bis {supported}"
    )]
    TooNew { found: u32, supported: u32 },
}

/// Alle Einstellungen von Franko.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct Settings {
    /// Version des Dateiformats, siehe [`SETTINGS_VERSION`].
    pub version: u32,
    /// Darstellung.
    pub appearance: Appearance,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            version: SETTINGS_VERSION,
            appearance: Appearance::default(),
        }
    }
}

/// Einstellungsseite „Darstellung“.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct Appearance {
    /// Farbschema: wie das System, hell oder dunkel.
    pub color_scheme: ColorScheme,
}

/// Farbschema laut Einstellungen.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ColorScheme {
    /// Folgt dem Betriebssystem (Default).
    #[default]
    System,
    Light,
    Dark,
}

/// Tatsächlich verwendetes Farbschema.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Light,
    Dark,
}

impl ColorScheme {
    /// Löst die Einstellung gegen das vom System gemeldete Schema auf.
    ///
    /// `system` ist `None`, solange das System (noch) nichts gemeldet hat; dann gilt hell.
    pub fn resolve(self, system: Option<Mode>) -> Mode {
        match self {
            ColorScheme::System => system.unwrap_or_default(),
            ColorScheme::Light => Mode::Light,
            ColorScheme::Dark => Mode::Dark,
        }
    }
}

impl Settings {
    /// Liest Einstellungen aus TOML. Fehlende Felder bekommen ihre Defaults; eine Datei aus einer
    /// neueren Franko-Version wird abgelehnt, damit sie nicht überschrieben wird.
    pub fn from_toml(text: &str) -> Result<Self, SettingsError> {
        let mut settings: Settings = toml::from_str(text)?;
        if settings.version > SETTINGS_VERSION {
            return Err(SettingsError::TooNew {
                found: settings.version,
                supported: SETTINGS_VERSION,
            });
        }
        // Migrationen älterer Formate kommen hier hinzu, sobald es welche gibt.
        settings.version = SETTINGS_VERSION;
        Ok(settings)
    }

    /// Schreibt die Einstellungen als TOML.
    pub fn to_toml(&self) -> Result<String, SettingsError> {
        Ok(toml::to_string_pretty(self)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_have_current_version_and_follow_system() {
        let s = Settings::default();
        assert_eq!(s.version, SETTINGS_VERSION);
        assert_eq!(s.appearance.color_scheme, ColorScheme::System);
    }

    #[test]
    fn roundtrip_keeps_values_and_writes_version() {
        let mut s = Settings::default();
        s.appearance.color_scheme = ColorScheme::Dark;
        let text = s.to_toml().unwrap();
        assert!(text.contains("version = 1"), "{text}");
        assert!(text.contains("color-scheme = \"dark\""), "{text}");
        assert_eq!(Settings::from_toml(&text).unwrap(), s);
    }

    #[test]
    fn empty_file_gives_defaults() {
        assert_eq!(Settings::from_toml("").unwrap(), Settings::default());
    }

    #[test]
    fn newer_file_is_rejected() {
        let err = Settings::from_toml("version = 99").unwrap_err();
        assert!(matches!(err, SettingsError::TooNew { found: 99, .. }));
    }

    #[test]
    fn broken_file_is_an_error() {
        assert!(matches!(
            Settings::from_toml("version = ["),
            Err(SettingsError::Parse(_))
        ));
    }

    #[test]
    fn color_scheme_resolution() {
        assert_eq!(ColorScheme::System.resolve(Some(Mode::Dark)), Mode::Dark);
        assert_eq!(ColorScheme::System.resolve(None), Mode::Light);
        assert_eq!(ColorScheme::Light.resolve(Some(Mode::Dark)), Mode::Light);
        assert_eq!(ColorScheme::Dark.resolve(Some(Mode::Light)), Mode::Dark);
    }
}
