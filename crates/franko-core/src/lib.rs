//! Domänenmodell von Franko ohne I/O.
//!
//! Hier liegt die testbare Logik: Einstellungen, Konten, später Rollen, Aktionen, Threads und Undo.
//! Die Crate hängt weder von Iced noch von Tokio noch vom Netz ab.

pub mod account;
pub mod action;
pub mod buttons;
pub mod contacts;
pub mod credentials;
pub mod external;
pub mod i18n;
pub mod keyrefresh;
pub mod keys;
pub mod layout;
pub mod mailbox;
pub mod mailto;
pub mod notify;
pub mod richtext;
pub mod roles;
pub mod sasl;
pub mod secret;
pub mod selection;
pub mod settings;
pub mod signature;
pub mod thread;
pub mod undo;
