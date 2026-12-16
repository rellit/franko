//! Kontakte (ADR 0015): das kleine Adressbuch in `contacts.vcf`, die Adressbücher des Systems
//! (nur lesend) und die Reihenfolge der Vorschläge beim Schreiben.
//!
//! Änderungen gelten sofort und werden sofort gespeichert. Entfernen lässt sich rückgängig
//! machen (Leiste über der Liste in den Einstellungen).

use std::collections::HashSet;
use std::path::PathBuf;

use franko_core::contacts::{AddressBook, Contact, Imported};
use franko_core::i18n::{tr, trf};
use franko_store::KnownAddress;
use iced::Task;

use super::{Franko, Message};
use crate::contacts_file;
use crate::sync::CacheLocation;
use crate::system_contacts::{self, SystemContacts};

/// Beschriftungen (auch für Tests).
pub const ADD_SENDER: &str = "Zu Kontakten hinzufügen";
pub const ADD: &str = "Kontakt hinzufügen";
pub const IMPORT: &str = "Importieren …";
pub const EXPORT: &str = "Exportieren …";
pub const SYSTEM: &str = "Adressbücher des Systems einbeziehen";

/// Zustand der Kontakte.
#[derive(Debug, Default)]
pub struct Contacts {
    pub book: AddressBook,
    /// Datei; `None` ohne Datenordner (Tests).
    pub path: Option<PathBuf>,
    /// Lesen ist gescheitert: nicht speichern, sonst ginge die Datei verloren.
    pub read_failed: bool,
    /// Adressbücher des Systems; `None`, solange nicht gelesen (oder ausgeschaltet).
    pub system: Option<SystemContacts>,
    /// Suche in der Liste.
    pub query: String,
    /// Kennung des Kontakts, der gerade bearbeitet wird.
    pub editing: Option<String>,
    /// Adressen des bearbeiteten Kontakts, wie getippt.
    pub emails_input: String,
    /// Zuletzt entfernter Kontakt (für „Rückgängig“).
    pub removed: Option<Contact>,
    /// Ergebnis des letzten Imports oder Exports.
    pub notice: Option<String>,
}

impl Contacts {
    /// Liest `contacts.vcf` aus dem Datenordner.
    pub fn load(cache: &CacheLocation) -> Self {
        let CacheLocation::Disk { data, .. } = cache else {
            return Self::default();
        };
        let path = contacts_file::path(data);
        match contacts_file::load(&path) {
            Ok(book) => Self {
                book,
                path: Some(path),
                ..Self::default()
            },
            Err(e) => {
                tracing::warn!("Kontakte nicht lesbar: {e}");
                Self {
                    path: Some(path),
                    read_failed: true,
                    ..Self::default()
                }
            }
        }
    }

    fn save(&self) {
        if self.read_failed {
            return;
        }
        if let Some(path) = &self.path
            && let Err(e) = contacts_file::save(path, &self.book)
        {
            tracing::warn!("Kontakte nicht gespeichert: {e}");
        }
    }

    fn editing_mut(&mut self) -> Option<&mut Contact> {
        let uid = self.editing.as_deref()?;
        self.book.contacts.iter_mut().find(|c| c.uid == uid)
    }

    /// Kontakte, die zur Suche passen.
    pub fn filtered(&self) -> Vec<&Contact> {
        let q = self.query.trim().to_lowercase();
        self.book
            .contacts
            .iter()
            .filter(|c| {
                q.is_empty()
                    || c.name.to_lowercase().contains(&q)
                    || c.emails.iter().any(|e| e.to_lowercase().contains(&q))
                    || c.note.to_lowercase().contains(&q)
            })
            .collect()
    }

    /// Schließt den Editor; ein Kontakt ganz ohne Adresse fällt dabei weg.
    fn close_editor(&mut self) {
        if let Some(uid) = self.editing.take()
            && self
                .book
                .contacts
                .iter()
                .any(|c| c.uid == uid && c.emails.is_empty() && c.name.trim().is_empty())
        {
            self.book.remove(&uid);
        }
        self.emails_input.clear();
    }
}

/// Nachrichten der Kontakte.
#[derive(Debug, Clone)]
pub enum ContactsMsg {
    Query(String),
    Add,
    /// Kontakt zum Bearbeiten öffnen (`None` schließt den Editor).
    Edit(Option<String>),
    Name(String),
    Emails(String),
    Note(String),
    Remove(String),
    Restore,
    Import,
    Imported(Result<(Vec<Contact>, usize), String>),
    Export,
    Exported(Result<String, String>),
    /// Adressbücher des Systems ein- oder ausschalten.
    System(bool),
    SystemLoaded(SystemContacts),
    /// Absender einer Mail übernehmen.
    AddSender {
        name: String,
        email: String,
    },
    Noop,
}

/// Adressen aus dem Feld „Adressen“ (durch Komma, Semikolon, Leerzeichen getrennt).
pub fn parse_emails(input: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for part in input.split([',', ';', ' ', '\n', '\t']) {
        let part = part.trim().trim_start_matches('<').trim_end_matches('>');
        if part.contains('@') && !out.iter().any(|e| e.eq_ignore_ascii_case(part)) {
            out.push(part.to_owned());
        }
    }
    out
}

/// Meldung nach einem Import.
pub fn import_text(r: Imported) -> String {
    let mut parts = vec![trf("{count} Kontakte importiert", &[("count", &r.added)])];
    if r.merged > 0 {
        parts.push(trf("{count} ergänzt", &[("count", &r.merged)]));
    }
    if r.skipped > 0 {
        parts.push(trf(
            "{count} ohne Adresse übersprungen",
            &[("count", &r.skipped)],
        ));
    }
    parts.join(" · ")
}

/// Vorschläge beim Schreiben: erst die eigenen Kontakte, dann die Adressbücher des Systems,
/// dann gesehene Adressen; jede Adresse einmal.
pub fn suggestion_pool(
    book: &AddressBook,
    system: Option<&SystemContacts>,
    seen: &[KnownAddress],
) -> Vec<KnownAddress> {
    let mut out = Vec::with_capacity(seen.len() + book.contacts.len());
    let mut emails = HashSet::new();
    let contacts = book
        .contacts
        .iter()
        .chain(system.into_iter().flat_map(|s| s.contacts.iter()));
    for c in contacts {
        for e in &c.emails {
            let email = e.to_lowercase();
            if emails.insert(email.clone()) {
                out.push(KnownAddress {
                    name: (!c.name.is_empty()).then(|| c.name.clone()),
                    email,
                    count: i64::MAX,
                });
            }
        }
    }
    for k in seen {
        if emails.insert(k.email.clone()) {
            out.push(k.clone());
        }
    }
    out
}

impl Franko {
    pub(super) fn contacts_update(&mut self, msg: ContactsMsg) -> Task<Message> {
        let c = &mut self.contacts;
        match msg {
            ContactsMsg::Query(q) => {
                c.query = q;
                Task::none()
            }
            ContactsMsg::Add => {
                c.close_editor();
                let contact = Contact {
                    uid: new_uid(),
                    ..Contact::default()
                };
                c.editing = Some(contact.uid.clone());
                c.book.contacts.insert(0, contact);
                c.query.clear();
                Task::none()
            }
            ContactsMsg::Edit(uid) => {
                c.close_editor();
                if let Some(uid) = uid
                    && let Some(contact) = c.book.contacts.iter().find(|x| x.uid == uid)
                {
                    c.emails_input = contact.emails.join(", ");
                    c.editing = Some(uid);
                }
                c.save();
                Task::none()
            }
            ContactsMsg::Name(name) => {
                if let Some(contact) = c.editing_mut() {
                    contact.name = name;
                    c.save();
                }
                Task::none()
            }
            ContactsMsg::Emails(input) => {
                let emails = parse_emails(&input);
                c.emails_input = input;
                if let Some(contact) = c.editing_mut() {
                    contact.emails = emails;
                    c.save();
                }
                Task::none()
            }
            ContactsMsg::Note(note) => {
                if let Some(contact) = c.editing_mut() {
                    contact.note = note;
                    c.save();
                }
                Task::none()
            }
            ContactsMsg::Remove(uid) => {
                if c.editing.as_deref() == Some(uid.as_str()) {
                    c.editing = None;
                    c.emails_input.clear();
                }
                c.removed = c.book.remove(&uid);
                c.save();
                Task::none()
            }
            ContactsMsg::Restore => {
                if let Some(contact) = c.removed.take() {
                    c.book.put(contact);
                    c.save();
                }
                Task::none()
            }
            ContactsMsg::Import => Task::perform(
                async {
                    let file = rfd::AsyncFileDialog::new()
                        .set_title(tr("Kontakte importieren"))
                        .add_filter("vCard", &["vcf", "vcard"])
                        .pick_file()
                        .await?;
                    let bytes = file.read().await;
                    let text = String::from_utf8_lossy(&bytes);
                    let (book, skipped) = AddressBook::parse(&text);
                    Some(Ok((book.contacts, skipped)))
                },
                |r| match r {
                    Some(r) => Message::Contacts(ContactsMsg::Imported(r)),
                    None => Message::Contacts(ContactsMsg::Noop),
                },
            ),
            ContactsMsg::Imported(Ok((list, skipped))) => {
                c.close_editor();
                let report = c.book.import(list, skipped);
                c.notice = Some(import_text(report));
                c.save();
                Task::none()
            }
            ContactsMsg::Imported(Err(e)) | ContactsMsg::Exported(Err(e)) => {
                c.notice = Some(e);
                Task::none()
            }
            ContactsMsg::Export => {
                let book = c.book.clone();
                Task::perform(
                    async move {
                        let file = rfd::AsyncFileDialog::new()
                            .set_title(tr("Kontakte exportieren"))
                            .set_file_name(format!("{}.vcf", tr("kontakte")))
                            .save_file()
                            .await?;
                        let path = file.path().to_path_buf();
                        let count = book.contacts.len();
                        Some(match contacts_file::export(&path, &book) {
                            Ok(()) => Ok(trf("{count} Kontakte exportiert", &[("count", &count)])),
                            Err(e) => Err(trf("Export fehlgeschlagen: {error}", &[("error", &e)])),
                        })
                    },
                    |r| match r {
                        Some(r) => Message::Contacts(ContactsMsg::Exported(r)),
                        None => Message::Contacts(ContactsMsg::Noop),
                    },
                )
            }
            ContactsMsg::Exported(Ok(text)) => {
                c.notice = Some(text);
                Task::none()
            }
            ContactsMsg::System(on) => {
                self.settings.contacts.system_address_books = on;
                self.save_settings();
                if on {
                    self.load_system_contacts()
                } else {
                    self.contacts.system = None;
                    Task::none()
                }
            }
            ContactsMsg::SystemLoaded(found) => {
                if self.settings.contacts.system_address_books {
                    c.system = Some(found);
                }
                Task::none()
            }
            ContactsMsg::AddSender { name, email } => {
                if c.book.add(&name, &email) {
                    c.save();
                }
                Task::none()
            }
            ContactsMsg::Noop => Task::none(),
        }
    }

    /// Liest die Adressbücher des Systems im Hintergrund.
    pub(super) fn load_system_contacts(&self) -> Task<Message> {
        if !self.settings.contacts.system_address_books {
            return Task::none();
        }
        // Ohne Datenordner (Tests, Bilder für die Website) bleiben die echten Adressbücher des
        // Rechners unberührt: Ihre Namen und Zahlen gehören in kein Testprotokoll und kein Bild.
        if self.contacts.path.is_none() {
            return Task::done(Message::Contacts(ContactsMsg::SystemLoaded(
                SystemContacts::default(),
            )));
        }
        Task::perform(system_contacts::load(), |found| {
            Message::Contacts(ContactsMsg::SystemLoaded(found))
        })
    }

    /// Alle Adressen für Vorschläge beim Schreiben.
    pub(super) fn suggestion_pool(&self) -> Vec<KnownAddress> {
        suggestion_pool(
            &self.contacts.book,
            self.contacts.system.as_ref(),
            &self.known,
        )
    }

    /// Steht die Adresse schon in den Kontakten?
    pub fn is_contact(&self, email: &str) -> bool {
        self.contacts.book.find(email).is_some()
    }
}

/// Kennung für einen neuen Kontakt.
fn new_uid() -> String {
    use rand::RngCore as _;
    let mut raw = [0u8; 16];
    rand::thread_rng().fill_bytes(&mut raw);
    let hex: String = raw.iter().map(|b| format!("{b:02x}")).collect();
    format!("franko-{hex}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn emails_from_free_input() {
        assert_eq!(
            parse_emails("anna@example.org, <a.s@work.example>; kein-at  ANNA@example.org\nb@x.de"),
            ["anna@example.org", "a.s@work.example", "b@x.de"]
        );
        assert!(parse_emails("  ").is_empty());
    }

    #[test]
    fn contacts_come_before_system_and_seen_addresses() {
        let mut book = AddressBook::default();
        book.add("Anna Smith", "Anna@Example.org");
        let system = SystemContacts {
            contacts: vec![
                Contact::new("Anna S.", "anna@example.org"),
                Contact::new("Bob", "bob@example.org"),
            ],
            sources: vec!["GNOME"],
        };
        let seen = vec![
            KnownAddress {
                name: Some("Carol".into()),
                email: "carol@example.org".into(),
                count: 3,
            },
            KnownAddress {
                name: None,
                email: "bob@example.org".into(),
                count: 9,
            },
        ];
        let pool = suggestion_pool(&book, Some(&system), &seen);
        let emails: Vec<&str> = pool.iter().map(|k| k.email.as_str()).collect();
        assert_eq!(
            emails,
            ["anna@example.org", "bob@example.org", "carol@example.org"]
        );
        assert_eq!(
            pool[0].name.as_deref(),
            Some("Anna Smith"),
            "eigener Kontakt gewinnt"
        );
        assert_eq!(pool[1].name.as_deref(), Some("Bob"), "Name aus dem System");
    }
}
