//! Einrichtungs-Hinweis für Linux: Was fehlt der Prüfung (`libhunspell`, Wörterbücher), und mit
//! welchem Befehl installiert man es auf diesem System? Reine Logik – das Lesen von
//! `/etc/os-release` und das Suchen übernehmen [`crate::missing`] und [`os_release`].
//!
//! Vorgeschlagen werden Wörterbücher für Deutsch und Englisch (die Sprachen der Oberfläche); die
//! Hilfe „Rechtschreibprüfung“ nennt die Pakete auch für andere Systeme.

/// Was unter Linux für die Prüfung fehlt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Missing {
    /// `libhunspell` lässt sich nicht laden.
    pub library: bool,
    /// Kein Hunspell-Wörterbuch in den üblichen Ordnern.
    pub dictionaries: bool,
}

impl Missing {
    pub fn any(&self) -> bool {
        self.library || self.dictionaries
    }
}

/// Paketfamilie mit eigenen Paketnamen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Family {
    /// Arch, Manjaro, EndeavourOS … (`pacman`).
    Arch,
    /// Debian, Ubuntu, Linux Mint, Pop!_OS … (`apt`).
    Debian,
    /// Fedora, RHEL, AlmaLinux, Rocky … (`dnf`).
    Fedora,
}

/// Das laufende System laut `os-release`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct System {
    /// Anzeigename (`NAME`, sonst `ID`).
    pub name: String,
    pub family: Family,
}

/// Wert eines Schlüssels aus `os-release` (ohne Anführungszeichen).
fn value<'a>(os_release: &'a str, key: &str) -> Option<&'a str> {
    os_release.lines().find_map(|line| {
        let (k, v) = line.trim().split_once('=')?;
        (k == key).then(|| v.trim().trim_matches(['"', '\'']))
    })
}

/// Erkennt die Paketfamilie aus dem Inhalt von `/etc/os-release` (`ID`, dann `ID_LIKE`);
/// `None` bei unbekannten Systemen.
pub fn system(os_release: &str) -> Option<System> {
    let id = value(os_release, "ID").unwrap_or_default();
    let like = value(os_release, "ID_LIKE").unwrap_or_default();
    let family = std::iter::once(id)
        .chain(like.split_whitespace())
        .find_map(|id| match id.to_ascii_lowercase().as_str() {
            "arch" => Some(Family::Arch),
            "debian" | "ubuntu" => Some(Family::Debian),
            "fedora" | "rhel" | "centos" => Some(Family::Fedora),
            _ => None,
        })?;
    let name = value(os_release, "NAME")
        .filter(|n| !n.is_empty())
        .unwrap_or(id);
    Some(System {
        name: name.to_owned(),
        family,
    })
}

/// Was zu installieren ist und wie.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hint {
    /// Anzeigename des Systems.
    pub system: String,
    pub packages: Vec<&'static str>,
    /// Befehl für das Terminal.
    pub command: String,
}

/// Pakete und Befehl für das System; `None`, wenn nichts fehlt.
pub fn hint(system: &System, missing: Missing) -> Option<Hint> {
    if !missing.any() {
        return None;
    }
    let (library, dictionaries, install): (&str, [&str; 2], &str) = match system.family {
        Family::Arch => (
            "hunspell",
            ["hunspell-de", "hunspell-en_us"],
            "sudo pacman -S --needed",
        ),
        Family::Debian => (
            "libhunspell-1.7-0",
            ["hunspell-de-de", "hunspell-en-us"],
            "sudo apt install",
        ),
        Family::Fedora => (
            "hunspell",
            ["hunspell-de", "hunspell-en-US"],
            "sudo dnf install",
        ),
    };
    let mut packages = Vec::new();
    if missing.library {
        packages.push(library);
    }
    if missing.dictionaries {
        packages.extend(dictionaries);
    }
    Some(Hint {
        system: system.name.clone(),
        command: format!("{install} {}", packages.join(" ")),
        packages,
    })
}

/// Liest `os-release` des Systems (`/etc/os-release`, sonst `/usr/lib/os-release`).
pub fn os_release() -> Option<String> {
    ["/etc/os-release", "/usr/lib/os-release"]
        .iter()
        .find_map(|path| std::fs::read_to_string(path).ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    const ARCH: &str = "NAME=\"Arch Linux\"\nPRETTY_NAME=\"Arch Linux\"\nID=arch\n";
    const MANJARO: &str = "NAME=\"Manjaro Linux\"\nID=manjaro\nID_LIKE=arch\n";
    const DEBIAN: &str =
        "PRETTY_NAME=\"Debian GNU/Linux 13 (trixie)\"\nNAME=\"Debian GNU/Linux\"\nID=debian\n";
    const UBUNTU: &str = "NAME=\"Ubuntu\"\nVERSION=\"24.04 LTS\"\nID=ubuntu\nID_LIKE=debian\n";
    const MINT: &str = "NAME=\"Linux Mint\"\nID=linuxmint\nID_LIKE=\"ubuntu debian\"\n";
    const FEDORA: &str = "NAME=\"Fedora Linux\"\nVERSION=\"41\"\nID=fedora\n";
    const ALMA: &str = "NAME=\"AlmaLinux\"\nID=\"almalinux\"\nID_LIKE=\"rhel centos fedora\"\n";
    const SUSE: &str =
        "NAME=\"openSUSE Tumbleweed\"\nID=\"opensuse-tumbleweed\"\nID_LIKE=\"opensuse suse\"\n";

    fn family(os: &str) -> Option<Family> {
        system(os).map(|s| s.family)
    }

    #[test]
    fn recognizes_the_four_families_and_their_children() {
        assert_eq!(family(ARCH), Some(Family::Arch));
        assert_eq!(family(MANJARO), Some(Family::Arch));
        assert_eq!(family(DEBIAN), Some(Family::Debian));
        assert_eq!(family(UBUNTU), Some(Family::Debian));
        assert_eq!(family(MINT), Some(Family::Debian));
        assert_eq!(family(FEDORA), Some(Family::Fedora));
        assert_eq!(family(ALMA), Some(Family::Fedora));
        assert_eq!(family(SUSE), None, "unbekannt: Verweis auf die Hilfe");
        assert_eq!(family(""), None);
    }

    #[test]
    fn display_name_comes_from_name_without_quotes() {
        assert_eq!(system(UBUNTU).unwrap().name, "Ubuntu");
        assert_eq!(system(MINT).unwrap().name, "Linux Mint");
        assert_eq!(system("ID=arch\n").unwrap().name, "arch");
    }

    #[test]
    fn dictionaries_only_when_the_library_is_there() {
        let missing = Missing {
            library: false,
            dictionaries: true,
        };
        let h = hint(&system(ARCH).unwrap(), missing).unwrap();
        assert_eq!(
            h.command,
            "sudo pacman -S --needed hunspell-de hunspell-en_us"
        );
        assert_eq!(h.system, "Arch Linux");
        let h = hint(&system(UBUNTU).unwrap(), missing).unwrap();
        assert_eq!(h.command, "sudo apt install hunspell-de-de hunspell-en-us");
        let h = hint(&system(FEDORA).unwrap(), missing).unwrap();
        assert_eq!(h.command, "sudo dnf install hunspell-de hunspell-en-US");
    }

    #[test]
    fn library_first_when_it_is_missing_too() {
        let both = Missing {
            library: true,
            dictionaries: true,
        };
        assert_eq!(
            hint(&system(DEBIAN).unwrap(), both).unwrap().packages,
            ["libhunspell-1.7-0", "hunspell-de-de", "hunspell-en-us"]
        );
        let library = Missing {
            library: true,
            dictionaries: false,
        };
        assert_eq!(
            hint(&system(FEDORA).unwrap(), library).unwrap().command,
            "sudo dnf install hunspell"
        );
        assert_eq!(hint(&system(ARCH).unwrap(), Missing::default()), None);
    }
}
