//! Das kleine Adressbuch auf der Platte (ADR 0015): `contacts.vcf` im Datenordner.
//!
//! Geschrieben wird atomar (temporäre Datei + Umbenennen), wie die Einstellungen. Fehlt die
//! Datei, ist das Adressbuch leer. Scheitert das Lesen, speichert die App nicht (sonst ginge
//! die Datei verloren).

use std::io::Write as _;
use std::path::{Path, PathBuf};

use franko_core::contacts::AddressBook;

/// Name der Datei im Datenordner.
pub const FILE_NAME: &str = "contacts.vcf";

/// Pfad der Datei.
pub fn path(data_dir: &Path) -> PathBuf {
    data_dir.join(FILE_NAME)
}

/// Liest das Adressbuch; eine fehlende Datei ergibt ein leeres.
pub fn load(path: &Path) -> std::io::Result<AddressBook> {
    match std::fs::read(path) {
        Ok(bytes) => {
            let text = String::from_utf8_lossy(&bytes);
            Ok(AddressBook::parse(&text).0)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(AddressBook::default()),
        Err(e) => Err(e),
    }
}

/// Schreibt das Adressbuch atomar.
pub fn save(path: &Path, book: &AddressBook) -> std::io::Result<()> {
    write_atomic(path, book.to_vcard().as_bytes())
}

/// Schreibt Kontakte in eine beliebige Datei (Export).
pub fn export(path: &Path, book: &AddressBook) -> std::io::Result<()> {
    export_text(path, &book.to_vcard())
}

/// Schreibt fertigen vCard-Text in eine beliebige Datei (Export, auch mit Schlüsseln).
pub fn export_text(path: &Path, text: &str) -> std::io::Result<()> {
    write_atomic(path, text.as_bytes())
}

fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    {
        let mut file = std::fs::File::create(&tmp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
    }
    std::fs::rename(&tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("franko-contacts-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn missing_file_is_an_empty_book() {
        let dir = temp_dir("missing");
        assert_eq!(load(&path(&dir)).unwrap(), AddressBook::default());
    }

    #[test]
    fn save_and_load_round_trip() {
        let dir = temp_dir("roundtrip");
        let mut book = AddressBook::default();
        book.add("Anna Smith", "anna@example.org");
        book.add("Bob", "bob@example.org");
        save(&path(&dir), &book).unwrap();
        assert_eq!(load(&path(&dir)).unwrap(), book);
        assert!(!dir.join("contacts.vcf.tmp").exists(), "keine Reste");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
