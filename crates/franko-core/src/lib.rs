//! Domänenmodell von Franko ohne I/O.
//!
//! Hier liegt die testbare Logik: Einstellungen, Konten, später Rollen, Aktionen, Threads und Undo.
//! Die Crate hängt weder von Iced noch von Tokio noch vom Netz ab.

pub mod settings;
