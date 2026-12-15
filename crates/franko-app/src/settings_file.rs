//! Lesen und Schreiben von `settings.toml`.

use std::io::Write as _;
use std::path::{Path, PathBuf};

use franko_core::settings::{Settings, SettingsError};

/// Ergebnis des Ladens.
#[derive(Debug)]
pub struct Loaded {
    pub settings: Settings,
    /// `false`, wenn die Datei nicht überschrieben werden darf (z. B. aus einer neueren Version).
    pub writable: bool,
}

/// Lädt die Einstellungen. Fehlt die Datei, gelten die Defaults. Eine kaputte Datei wird
/// beiseitegelegt (`settings.toml.defekt`), statt sie stillschweigend zu überschreiben.
pub fn load(path: &Path) -> Loaded {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Loaded {
                settings: Settings::default(),
                writable: true,
            };
        }
        Err(e) => {
            tracing::error!(error = %e, "Einstellungen nicht lesbar, verwende Defaults");
            return Loaded {
                settings: Settings::default(),
                writable: false,
            };
        }
    };
    match Settings::from_toml(&text) {
        Ok(settings) => Loaded {
            settings,
            writable: true,
        },
        Err(e @ SettingsError::TooNew { .. }) => {
            tracing::error!(error = %e, "Einstellungen bleiben unverändert");
            Loaded {
                settings: Settings::default(),
                writable: false,
            }
        }
        Err(e) => {
            let backup = backup_path(path);
            tracing::error!(error = %e, backup = %backup.display(), "Einstellungen defekt, lege sie beiseite");
            let writable = std::fs::rename(path, &backup).is_ok();
            Loaded {
                settings: Settings::default(),
                writable,
            }
        }
    }
}

fn backup_path(path: &Path) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(".defekt");
    path.with_file_name(name)
}

/// Schreibt die Einstellungen atomar (temporäre Datei + Umbenennen).
pub fn save(path: &Path, settings: &Settings) -> std::io::Result<()> {
    let text = settings.to_toml().map_err(std::io::Error::other)?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("toml.tmp");
    {
        let mut file = std::fs::File::create(&tmp)?;
        file.write_all(text.as_bytes())?;
        file.sync_all()?;
    }
    std::fs::rename(&tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use franko_core::settings::ColorScheme;

    fn temp_dir(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("franko-settings-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn missing_file_gives_defaults() {
        let dir = temp_dir("missing");
        let loaded = load(&dir.join("settings.toml"));
        assert_eq!(loaded.settings, Settings::default());
        assert!(loaded.writable);
    }

    #[test]
    fn save_then_load_roundtrip() {
        let dir = temp_dir("roundtrip");
        let path = dir.join("sub/settings.toml");
        let mut s = Settings::default();
        s.appearance.color_scheme = ColorScheme::Light;
        save(&path, &s).unwrap();
        assert_eq!(load(&path).settings, s);
        assert!(!path.with_extension("toml.tmp").exists());
    }

    #[test]
    fn broken_file_is_moved_aside() {
        let dir = temp_dir("broken");
        let path = dir.join("settings.toml");
        std::fs::write(&path, "version = [").unwrap();
        let loaded = load(&path);
        assert_eq!(loaded.settings, Settings::default());
        assert!(dir.join("settings.toml.defekt").exists());
        assert!(!path.exists());
    }

    #[test]
    fn newer_file_is_not_writable() {
        let dir = temp_dir("newer");
        let path = dir.join("settings.toml");
        std::fs::write(&path, "version = 42").unwrap();
        let loaded = load(&path);
        assert!(!loaded.writable);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "version = 42");
    }
}
