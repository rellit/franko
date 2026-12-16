//! Eigenes Wörterbuch (M11): Wörter, die Franko nie als Fehler markiert. Eine Textdatei mit einem
//! Wort pro Zeile im Datenordner, unabhängig von der Plattform.

use std::collections::BTreeSet;
use std::io::Write as _;
use std::path::{Path, PathBuf};

/// Name der Datei im Datenordner.
pub const FILE_NAME: &str = "woerterbuch.txt";

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UserDictionary {
    words: BTreeSet<String>,
    path: Option<PathBuf>,
}

impl UserDictionary {
    /// Liest die Datei; fehlt sie, ist das Wörterbuch leer.
    pub fn load(path: &Path) -> std::io::Result<Self> {
        let words = match std::fs::read_to_string(path) {
            Ok(text) => text
                .lines()
                .map(str::trim)
                .filter(|w| !w.is_empty() && !w.starts_with('#'))
                .map(str::to_owned)
                .collect(),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => BTreeSet::new(),
            Err(e) => return Err(e),
        };
        Ok(Self {
            words,
            path: Some(path.to_path_buf()),
        })
    }

    /// Steht das Wort im Wörterbuch? Ein großgeschriebenes Satzanfangswort passt auch zu
    /// einem klein eingetragenen.
    pub fn contains(&self, word: &str) -> bool {
        if self.words.contains(word) {
            return true;
        }
        let mut chars = word.chars();
        match chars.next() {
            Some(first) if first.is_uppercase() => {
                let lower: String = first.to_lowercase().chain(chars).collect();
                self.words.contains(&lower)
            }
            _ => false,
        }
    }

    /// Nimmt ein Wort auf und speichert sofort (atomar).
    pub fn add(&mut self, word: &str) -> std::io::Result<()> {
        let word = word.trim();
        if word.is_empty() || !self.words.insert(word.to_owned()) {
            return Ok(());
        }
        self.save()
    }

    /// Entfernt ein Wort und speichert.
    pub fn remove(&mut self, word: &str) -> std::io::Result<()> {
        if self.words.remove(word) {
            self.save()?;
        }
        Ok(())
    }

    pub fn words(&self) -> impl Iterator<Item = &str> {
        self.words.iter().map(String::as_str)
    }

    fn save(&self) -> std::io::Result<()> {
        let Some(path) = &self.path else {
            return Ok(());
        };
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let mut tmp = path.as_os_str().to_owned();
        tmp.push(".tmp");
        let tmp = PathBuf::from(tmp);
        {
            let mut file = std::fs::File::create(&tmp)?;
            for w in &self.words {
                writeln!(file, "{w}")?;
            }
            file.sync_all()?;
        }
        std::fs::rename(&tmp, path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn survives_a_restart() {
        let dir = std::env::temp_dir().join(format!("franko-dict-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join(FILE_NAME);
        let mut dict = UserDictionary::load(&path).unwrap();
        dict.add("Franko").unwrap();
        dict.add("imap").unwrap();
        dict.add("Franko").unwrap();
        let again = UserDictionary::load(&path).unwrap();
        assert_eq!(again.words().collect::<Vec<_>>(), ["Franko", "imap"]);
        assert!(again.contains("Imap"), "Satzanfang");
        assert!(
            !again.contains("franko"),
            "eingetragen groß, getippt klein: Fehler"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
