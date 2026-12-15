//! Ablage für Mail-Inhalte und Anhänge: Dateien neben der Datenbank, benannt nach ihrem SHA-256.
//! Gleiche Inhalte (z. B. eine Mail in zwei Ordnern) liegen nur einmal da.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use sha2::{Digest, Sha256};

use crate::StoreError;

#[derive(Debug)]
pub(crate) enum Blobs {
    Dir(PathBuf),
    Memory(Mutex<HashMap<String, Vec<u8>>>),
}

pub(crate) fn hash(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

impl Blobs {
    fn path(dir: &Path, hash: &str) -> PathBuf {
        dir.join(hash.get(..2).unwrap_or("00")).join(hash)
    }

    /// Legt Bytes ab und liefert ihren Hash.
    pub(crate) fn put(&self, bytes: &[u8]) -> Result<String, StoreError> {
        let hash = hash(bytes);
        match self {
            Blobs::Memory(map) => {
                lock(map).insert(hash.clone(), bytes.to_vec());
            }
            Blobs::Dir(dir) => {
                let path = Self::path(dir, &hash);
                if !path.exists() {
                    let parent = path.parent().unwrap_or(dir);
                    std::fs::create_dir_all(parent)?;
                    // Erst vollständig schreiben, dann umbenennen: kein halber Inhalt nach Absturz.
                    let tmp = parent.join(format!("{hash}.tmp"));
                    std::fs::write(&tmp, bytes)?;
                    std::fs::rename(&tmp, &path)?;
                }
            }
        }
        Ok(hash)
    }

    pub(crate) fn get(&self, hash: &str) -> Result<Option<Vec<u8>>, StoreError> {
        match self {
            Blobs::Memory(map) => Ok(lock(map).get(hash).cloned()),
            Blobs::Dir(dir) => match std::fs::read(Self::path(dir, hash)) {
                Ok(b) => Ok(Some(b)),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
                Err(e) => Err(e.into()),
            },
        }
    }

    pub(crate) fn delete(&self, hash: &str) -> Result<(), StoreError> {
        match self {
            Blobs::Memory(map) => {
                lock(map).remove(hash);
                Ok(())
            }
            Blobs::Dir(dir) => match std::fs::remove_file(Self::path(dir, hash)) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.into()),
                _ => Ok(()),
            },
        }
    }
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    // Ein Panic in einem anderen Thread macht die Daten nicht ungültig.
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}
