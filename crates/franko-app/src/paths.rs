//! Plattformübliche Verzeichnisse für Einstellungen, Daten und Cache.
//!
//! Die Zuordnung entspricht der Tabelle in `site/src/content/docs/erste-schritte/installation.mdx`.
//! Die Basisverzeichnisse liefert `etcetera` (MIT/Apache-2.0); `directories` scheidet aus, weil es
//! über `dirs-sys` die MPL-2.0-Crate `option-ext` mitbringt (siehe ADR 0004).
//!
//! Mit der Umgebungsvariable `FRANKO_PROFILE_DIR` liegen alle drei Verzeichnisse unterhalb eines
//! frei gewählten Ordners – für Tests und tragbare Installationen.

use std::path::{Path, PathBuf};

/// Umgebungsvariable, die alle Verzeichnisse unter einen Ordner legt.
pub const PROFILE_ENV: &str = "FRANKO_PROFILE_DIR";

/// Betriebssystem-Familie für die Pfadwahl.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform {
    Windows,
    MacOs,
    /// Linux und andere Unix-Systeme (XDG).
    Xdg,
}

impl Platform {
    pub const fn current() -> Self {
        if cfg!(windows) {
            Platform::Windows
        } else if cfg!(target_os = "macos") {
            Platform::MacOs
        } else {
            Platform::Xdg
        }
    }
}

/// Basisverzeichnisse des Systems (ohne Programmnamen).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BaseDirs {
    /// Windows: `%APPDATA%`, macOS: `~/Library/Preferences`, XDG: `~/.config`.
    pub config: PathBuf,
    /// Windows: `%APPDATA%`, macOS: `~/Library/Application Support`, XDG: `~/.local/share`.
    pub data: PathBuf,
    /// Windows: `%LOCALAPPDATA%`, macOS: `~/Library/Caches`, XDG: `~/.cache`.
    pub cache: PathBuf,
}

/// Die Verzeichnisse von Franko.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppPaths {
    /// Einstellungen (`settings.toml`).
    pub config_dir: PathBuf,
    /// Dauerhafte Daten: Cache-Datenbank mit Offline-Warteschlange, Protokoll.
    pub data_dir: PathBuf,
    /// Wegwerfbarer Cache: Mail-Inhalte und Anhänge.
    pub cache_dir: PathBuf,
}

/// Fehler bei der Pfadermittlung.
#[derive(Debug)]
pub struct PathsError(String);

impl std::fmt::Display for PathsError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Benutzerverzeichnisse nicht gefunden: {}", self.0)
    }
}

impl std::error::Error for PathsError {}

impl AppPaths {
    /// Leitet die Franko-Verzeichnisse aus den Basisverzeichnissen ab.
    pub fn for_platform(platform: Platform, base: &BaseDirs) -> Self {
        match platform {
            // %APPDATA%\Franko · %LOCALAPPDATA%\Franko
            Platform::Windows => {
                let local = base.cache.join("Franko");
                Self {
                    config_dir: base.config.join("Franko"),
                    cache_dir: local.join("Cache"),
                    data_dir: local,
                }
            }
            // ~/Library/Application Support/Franko · ~/Library/Caches/Franko
            Platform::MacOs => {
                let support = base.data.join("Franko");
                Self {
                    config_dir: support.clone(),
                    data_dir: support,
                    cache_dir: base.cache.join("Franko"),
                }
            }
            // ~/.config/franko · ~/.local/share/franko · ~/.cache/franko
            Platform::Xdg => Self {
                config_dir: base.config.join("franko"),
                data_dir: base.data.join("franko"),
                cache_dir: base.cache.join("franko"),
            },
        }
    }

    /// Alle Verzeichnisse unterhalb eines Profilordners.
    pub fn in_profile(root: &Path) -> Self {
        Self {
            config_dir: root.join("config"),
            data_dir: root.join("data"),
            cache_dir: root.join("cache"),
        }
    }

    /// Ermittelt die Verzeichnisse für dieses System (oder `FRANKO_PROFILE_DIR`).
    pub fn detect() -> Result<Self, PathsError> {
        if let Some(root) = std::env::var_os(PROFILE_ENV).filter(|v| !v.is_empty()) {
            return Ok(Self::in_profile(Path::new(&root)));
        }
        use etcetera::BaseStrategy as _;
        let strategy = etcetera::base_strategy::choose_native_strategy()
            .map_err(|e| PathsError(e.to_string()))?;
        let base = BaseDirs {
            config: strategy.config_dir(),
            data: strategy.data_dir(),
            cache: strategy.cache_dir(),
        };
        Ok(Self::for_platform(Platform::current(), &base))
    }

    /// Die Einstellungsdatei.
    pub fn settings_file(&self) -> PathBuf {
        self.config_dir.join("settings.toml")
    }

    /// Ordner für Protokolldateien.
    pub fn log_dir(&self) -> PathBuf {
        self.data_dir.join("logs")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(s: &str) -> PathBuf {
        PathBuf::from(s)
    }

    #[test]
    fn windows_matches_installation_table() {
        let base = BaseDirs {
            config: p(r"C:\Users\a\AppData\Roaming"),
            data: p(r"C:\Users\a\AppData\Roaming"),
            cache: p(r"C:\Users\a\AppData\Local"),
        };
        let paths = AppPaths::for_platform(Platform::Windows, &base);
        assert_eq!(paths.config_dir, base.config.join("Franko"));
        assert_eq!(paths.data_dir, base.cache.join("Franko"));
        assert!(paths.cache_dir.starts_with(base.cache.join("Franko")));
    }

    #[test]
    fn macos_matches_installation_table() {
        let base = BaseDirs {
            config: p("/Users/a/Library/Preferences"),
            data: p("/Users/a/Library/Application Support"),
            cache: p("/Users/a/Library/Caches"),
        };
        let paths = AppPaths::for_platform(Platform::MacOs, &base);
        assert_eq!(
            paths.config_dir,
            p("/Users/a/Library/Application Support/Franko")
        );
        assert_eq!(paths.data_dir, paths.config_dir);
        assert_eq!(paths.cache_dir, p("/Users/a/Library/Caches/Franko"));
    }

    #[test]
    fn xdg_matches_installation_table() {
        let base = BaseDirs {
            config: p("/home/a/.config"),
            data: p("/home/a/.local/share"),
            cache: p("/home/a/.cache"),
        };
        let paths = AppPaths::for_platform(Platform::Xdg, &base);
        assert_eq!(paths.config_dir, p("/home/a/.config/franko"));
        assert_eq!(paths.data_dir, p("/home/a/.local/share/franko"));
        assert_eq!(paths.cache_dir, p("/home/a/.cache/franko"));
        assert_eq!(
            paths.settings_file(),
            p("/home/a/.config/franko/settings.toml")
        );
        assert_eq!(paths.log_dir(), p("/home/a/.local/share/franko/logs"));
    }

    #[test]
    fn profile_dir_keeps_everything_together() {
        let paths = AppPaths::in_profile(Path::new("/tmp/profil"));
        for dir in [&paths.config_dir, &paths.data_dir, &paths.cache_dir] {
            assert!(dir.starts_with("/tmp/profil"));
        }
        assert_ne!(paths.config_dir, paths.data_dir);
    }

    #[test]
    fn detect_finds_directories_on_this_system() {
        // Ohne FRANKO_PROFILE_DIR müssen die echten Verzeichnisse auflösbar sein.
        let paths = AppPaths::detect().unwrap();
        assert!(paths.config_dir.is_absolute());
        assert!(paths.data_dir.is_absolute());
        assert!(paths.cache_dir.is_absolute());
    }
}
