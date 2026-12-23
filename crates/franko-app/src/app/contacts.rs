//! Kontakte (ADR 0015): das kleine Adressbuch in `contacts.vcf`, die Adressbücher des Systems
//! (nur lesend) und die Reihenfolge der Vorschläge beim Schreiben. OpenPGP-Schlüssel der
//! Kontakte (ADR 0023 §3): Abschnitt im Kontakt, Verweise in `contacts.vcf`, Export mit
//! Schlüsseln, eingebettete Schlüssel beim Import, Suche im Hintergrund für neue Kontakte.
//!
//! Änderungen gelten sofort und werden sofort gespeichert. Entfernen lässt sich rückgängig
//! machen (Leiste über der Liste in den Einstellungen).

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::time::Duration;

use franko_core::contacts::{AddressBook, Contact, Imported};
use franko_core::i18n::{tr, trf};
use franko_crypto::{KeyInfo, KeyRef, KeySource, Method, TofuRecord};
use franko_store::KnownAddress;
use iced::Task;

use super::{Franko, Message};
use crate::contacts_file;
use crate::crypto::{Crypto, Lookup};
use crate::sync::{self as engines, CacheLocation};
use crate::system_contacts::{self, SystemContacts};

/// Beschriftungen (auch für Tests).
pub const ADD_SENDER: &str = "Zu Kontakten hinzufügen";
pub const ADD: &str = "Kontakt hinzufügen";
pub const IMPORT: &str = "Importieren …";
pub const EXPORT: &str = "Exportieren …";
pub const EXPORT_KEYS: &str = "Mit Schlüsseln exportieren …";
pub const KEY_LOOKUP: &str = "Suchen";
pub const KEY_IMPORT: &str = "Importieren …";
pub const KEY_REMOVE: &str = "Entfernen";
pub const KEY_VERIFY: &str = "Als überprüft markieren";
pub const KEY_ACCEPT: &str = "Schlüssel übernehmen";

/// Pause zwischen zwei Adressen bei der Suche im Hintergrund (gedrosselt).
const BACKGROUND_PAUSE: Duration = Duration::from_millis(800);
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
    /// Schlüsselsuche für den bearbeiteten Kontakt läuft.
    pub key_busy: bool,
    /// Ergebnis der letzten Aktion im Abschnitt „OpenPGP-Schlüssel“.
    pub key_notice: Option<String>,
    /// Zuletzt entfernte Zuordnungen (für „Rückgängig“): Fingerabdruck und Einträge.
    pub unlinked: Option<(String, Vec<TofuRecord>)>,
}

/// Zustand eines Schlüssels im Abschnitt „OpenPGP-Schlüssel“ eines Kontakts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyState {
    /// Fingerabdruck vom Nutzer bestätigt.
    Verified,
    Accepted,
    /// Nur angeboten (aus einer Mail oder einer Suche nach Fingerabdruck).
    Offered,
    /// Nur ein Verweis (aus einer importierten vCard), der Schlüssel fehlt in der Ablage.
    Missing,
}

/// Eine Zeile im Abschnitt „OpenPGP-Schlüssel“.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyRow {
    pub fingerprint: String,
    /// Adressen des Kontakts, für die der Schlüssel gilt bzw. angeboten ist.
    pub emails: Vec<String>,
    pub state: KeyState,
    pub source: Option<KeySource>,
    pub info: Option<KeyInfo>,
}

/// Schlüssel eines Kontakts: je Adresse der angenommene oder angebotene, dazu Verweise ohne
/// Schlüssel in der Ablage. Liest nur aus dem Arbeitsspeicher.
pub fn key_rows(contact: &Contact, crypto: &Crypto) -> Vec<KeyRow> {
    let mut rows: Vec<KeyRow> = Vec::new();
    let mut add = |fpr: &str, email: &str, state: KeyState, source: Option<KeySource>| match rows
        .iter_mut()
        .find(|r| r.fingerprint == fpr)
    {
        Some(r) => {
            if !r.emails.iter().any(|e| e.eq_ignore_ascii_case(email)) {
                r.emails.push(email.to_owned());
            }
        }
        None => rows.push(KeyRow {
            fingerprint: fpr.to_owned(),
            emails: vec![email.to_owned()],
            state,
            source,
            info: crypto.openpgp_key(fpr),
        }),
    };
    for email in &contact.emails {
        if let Some(r) = crypto.accepted_for(email) {
            let state = if r.verified {
                KeyState::Verified
            } else {
                KeyState::Accepted
            };
            add(&r.fingerprint, email, state, Some(r.source));
        } else if let Some(o) = crypto.offer_for(email) {
            add(&o.fingerprint, email, KeyState::Offered, Some(o.source));
        }
    }
    for fpr in &contact.keys {
        if !rows.iter().any(|r| &r.fingerprint == fpr) && crypto.openpgp_key(fpr).is_none() {
            rows.push(KeyRow {
                fingerprint: fpr.clone(),
                emails: Vec::new(),
                state: KeyState::Missing,
                source: None,
                info: None,
            });
        }
    }
    rows
}

/// Übernimmt die in importierten vCards eingebetteten Schlüssel in die Ablage (wie ein Import von
/// Hand) und trägt ihre Fingerabdrücke beim Kontakt ein. Blockierend.
pub fn take_embedded(crypto: &Crypto, contacts: &mut [Contact]) -> usize {
    let mut count = 0;
    for c in contacts {
        for data in std::mem::take(&mut c.embedded) {
            match crypto.import_public(&data) {
                Ok(fprs) => {
                    for fpr in fprs {
                        if !c.keys.contains(&fpr) {
                            c.keys.push(fpr);
                        }
                        count += 1;
                    }
                }
                Err(e) => tracing::debug!("Schlüssel aus vCard nicht übernommen: {e}"),
            }
        }
    }
    count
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
        self.key_notice = None;
        self.unlinked = None;
    }

    fn editing(&self) -> Option<&Contact> {
        let uid = self.editing.as_deref()?;
        self.book.contacts.iter().find(|c| c.uid == uid)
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
    /// **Mit Schlüsseln exportieren …**
    ExportWithKeys,
    Exported(Result<String, String>),
    /// Abschnitt „OpenPGP-Schlüssel“ des bearbeiteten Kontakts: **Suchen**.
    LookupKeys,
    KeysLooked(Lookup, usize),
    /// **Importieren …** (Schlüsseldatei für den bearbeiteten Kontakt).
    ImportKey,
    KeyImported(Result<Vec<String>, String>),
    /// **Entfernen**: Zuordnung des Schlüssels zu den Adressen des Kontakts lösen.
    RemoveKey(String),
    KeyRemoved(String, Result<Vec<TofuRecord>, String>),
    RestoreKey,
    /// **Als überprüft markieren**.
    VerifyKey(String),
    /// **Schlüssel übernehmen** (angeboten).
    AcceptOffer(String, String),
    KeysChanged(Result<(), String>),
    /// Suche im Hintergrund (neue oder importierte Kontakte) fertig.
    BackgroundLooked,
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
                // Neue Adressen des geschlossenen Kontakts im Hintergrund suchen.
                let closed: Vec<String> = c.editing().map(|x| x.emails.clone()).unwrap_or_default();
                let lookup = self.contacts_background_lookup(closed, Vec::new());
                let c = &mut self.contacts;
                c.close_editor();
                if let Some(uid) = uid
                    && let Some(contact) = c.book.contacts.iter().find(|x| x.uid == uid)
                {
                    c.emails_input = contact.emails.join(", ");
                    c.editing = Some(uid);
                }
                c.save();
                lookup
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
            ContactsMsg::Import => {
                let crypto = self.crypto.clone();
                Task::perform(
                    async move {
                        let file = rfd::AsyncFileDialog::new()
                            .set_title(tr("Kontakte importieren"))
                            .add_filter("vCard", &["vcf", "vcard"])
                            .pick_file()
                            .await?;
                        let bytes = file.read().await;
                        let text = String::from_utf8_lossy(&bytes);
                        let (book, skipped) = AddressBook::parse(&text);
                        let mut list = book.contacts;
                        // Eingebettete Schlüssel wie einen Import von Hand übernehmen.
                        if let Some(crypto) = crypto {
                            let taken = engines::blocking(move || {
                                take_embedded(&crypto, &mut list);
                                Ok(list)
                            })
                            .await;
                            list = match taken {
                                Ok(list) => list,
                                Err(e) => return Some(Err(e)),
                            };
                        }
                        Some(Ok((list, skipped)))
                    },
                    |r| match r {
                        Some(r) => Message::Contacts(ContactsMsg::Imported(r)),
                        None => Message::Contacts(ContactsMsg::Noop),
                    },
                )
            }
            ContactsMsg::Imported(Ok((list, skipped))) => {
                c.close_editor();
                let new: Vec<String> = list
                    .iter()
                    .flat_map(|x| x.emails.iter())
                    .filter(|e| c.book.find(e).is_none())
                    .cloned()
                    .collect();
                let report = c.book.import(list, skipped);
                c.notice = Some(import_text(report));
                c.save();
                self.contacts_sync_keys();
                // Verweise ohne Schlüssel in der Ablage: nach dem Fingerabdruck suchen.
                let dangling: Vec<(String, Vec<String>)> = match &self.crypto {
                    Some(crypto) => self
                        .contacts
                        .book
                        .contacts
                        .iter()
                        .flat_map(|x| {
                            x.keys
                                .iter()
                                .filter(|k| crypto.openpgp_key(k).is_none())
                                .map(|k| (k.clone(), x.emails.clone()))
                        })
                        .collect(),
                    None => Vec::new(),
                };
                self.contacts_background_lookup(new, dangling)
            }
            ContactsMsg::Imported(Err(e)) | ContactsMsg::Exported(Err(e)) => {
                c.notice = Some(e);
                Task::none()
            }
            ContactsMsg::Export | ContactsMsg::ExportWithKeys => {
                let book = c.book.clone();
                let keys = matches!(msg, ContactsMsg::ExportWithKeys)
                    .then(|| self.crypto.clone())
                    .flatten();
                Task::perform(
                    async move {
                        let file = rfd::AsyncFileDialog::new()
                            .set_title(tr("Kontakte exportieren"))
                            .set_file_name(format!("{}.vcf", tr("kontakte")))
                            .save_file()
                            .await?;
                        let path = file.path().to_path_buf();
                        let count = book.contacts.len();
                        let text = match keys {
                            Some(crypto) => {
                                book.to_vcard_with_keys(|fpr| crypto.export_binary(fpr))
                            }
                            None => book.to_vcard(),
                        };
                        Some(match contacts_file::export_text(&path, &text) {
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
                    self.contacts_sync_keys();
                    return self.contacts_background_lookup(vec![email], Vec::new());
                }
                Task::none()
            }
            ContactsMsg::Noop => Task::none(),
            ContactsMsg::LookupKeys => {
                let (Some(crypto), Some(contact)) = (self.crypto.clone(), c.editing()) else {
                    return Task::none();
                };
                if c.key_busy {
                    return Task::none();
                }
                let emails = contact.emails.clone();
                let dangling: Vec<String> = contact
                    .keys
                    .iter()
                    .filter(|k| crypto.openpgp_key(k).is_none())
                    .cloned()
                    .collect();
                c.key_busy = true;
                c.key_notice = None;
                let dirs = self.settings.crypto.directories_in_order();
                Task::perform(
                    async move {
                        let found = crypto.lookup(emails.clone(), dirs.clone(), true).await;
                        let mut by_fpr = 0;
                        for fpr in dangling {
                            if crypto
                                .lookup_fingerprint(fpr, emails.clone(), dirs.clone())
                                .await
                            {
                                by_fpr += 1;
                            }
                        }
                        (found, by_fpr)
                    },
                    |(found, by_fpr)| Message::Contacts(ContactsMsg::KeysLooked(found, by_fpr)),
                )
            }
            ContactsMsg::KeysLooked(found, by_fpr) => {
                c.key_busy = false;
                c.key_notice = Some(if !found.found.is_empty() {
                    trf(
                        "Schlüssel gefunden für {emails}.",
                        &[("emails", &found.found.join(", "))],
                    )
                } else if !found.offered.is_empty() || by_fpr > 0 {
                    tr("Ein Schlüssel wurde gefunden und ist angeboten – übernimm ihn, wenn er passt.")
                        .to_owned()
                } else {
                    tr("Kein Schlüssel gefunden.").to_owned()
                });
                self.contacts_sync_keys();
                Task::none()
            }
            ContactsMsg::ImportKey => {
                let Some(crypto) = self.crypto.clone() else {
                    return Task::none();
                };
                Task::perform(
                    async move {
                        let file = rfd::AsyncFileDialog::new()
                            .set_title(tr("Schlüssel importieren"))
                            .add_filter(tr("OpenPGP-Schlüssel"), &["asc", "gpg", "pgp", "key"])
                            .pick_file()
                            .await?;
                        let bytes = file.read().await;
                        Some(engines::blocking(move || crypto.import_public(&bytes)).await)
                    },
                    |r| match r {
                        Some(r) => Message::Contacts(ContactsMsg::KeyImported(r)),
                        None => Message::Contacts(ContactsMsg::Noop),
                    },
                )
            }
            ContactsMsg::KeyImported(result) => {
                match result {
                    Ok(fprs) => {
                        let matching = self.crypto.as_ref().is_some_and(|crypto| {
                            c.editing().is_some_and(|contact| {
                                contact.emails.iter().any(|e| {
                                    crypto
                                        .accepted_for(e)
                                        .is_some_and(|r| fprs.contains(&r.fingerprint))
                                })
                            })
                        });
                        c.key_notice = Some(if matching {
                            tr("Schlüssel importiert.").to_owned()
                        } else {
                            tr("Schlüssel importiert, er gehört aber zu keiner Adresse dieses Kontakts.")
                                .to_owned()
                        });
                    }
                    Err(e) => c.key_notice = Some(e),
                }
                self.contacts_sync_keys();
                Task::none()
            }
            ContactsMsg::RemoveKey(fpr) => {
                let Some(contact) = c.editing() else {
                    return Task::none();
                };
                let emails = contact.emails.clone();
                if let Some(contact) = c.editing_mut() {
                    contact.keys.retain(|k| *k != fpr);
                }
                c.save();
                let Some(crypto) = self.crypto.clone() else {
                    return Task::none();
                };
                Task::perform(
                    engines::blocking({
                        let fpr = fpr.clone();
                        move || crypto.unlink(&emails, &fpr)
                    }),
                    move |r| Message::Contacts(ContactsMsg::KeyRemoved(fpr.clone(), r)),
                )
            }
            ContactsMsg::KeyRemoved(fpr, result) => {
                match result {
                    Ok(records) => {
                        c.unlinked = Some((fpr, records));
                        c.key_notice = None;
                    }
                    Err(e) => c.key_notice = Some(e),
                }
                self.contacts_sync_keys();
                Task::none()
            }
            ContactsMsg::RestoreKey => {
                let Some((fpr, records)) = c.unlinked.take() else {
                    return Task::none();
                };
                if let Some(contact) = c.editing_mut()
                    && !contact.keys.contains(&fpr)
                {
                    contact.keys.push(fpr);
                }
                c.save();
                let Some(crypto) = self.crypto.clone() else {
                    return Task::none();
                };
                Task::perform(engines::blocking(move || crypto.relink(records)), |r| {
                    Message::Contacts(ContactsMsg::KeysChanged(r))
                })
            }
            ContactsMsg::VerifyKey(fpr) => {
                let Some(crypto) = self.crypto.clone() else {
                    return Task::none();
                };
                Task::perform(
                    engines::blocking(move || crypto.set_trusted(&KeyRef::openpgp(fpr), true)),
                    |r| Message::Contacts(ContactsMsg::KeysChanged(r)),
                )
            }
            ContactsMsg::AcceptOffer(email, fpr) => {
                let Some(crypto) = self.crypto.clone() else {
                    return Task::none();
                };
                Task::perform(
                    engines::blocking(move || crypto.accept_offer(&email, &fpr)),
                    |r| Message::Contacts(ContactsMsg::KeysChanged(r)),
                )
            }
            ContactsMsg::KeysChanged(result) => {
                if let Err(e) = result {
                    c.key_notice = Some(e);
                }
                self.contacts_sync_keys();
                Task::none()
            }
            ContactsMsg::BackgroundLooked => {
                self.contacts_sync_keys();
                Task::none()
            }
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

    /// Gleicht die Schlüssel in `contacts.vcf` mit der Schlüsselablage ab und speichert, wenn
    /// sich etwas geändert hat (nach jeder Änderung an Schlüsseln).
    pub fn contacts_sync_keys(&mut self) {
        let Some(crypto) = &self.crypto else {
            return;
        };
        let accepted: HashMap<String, String> = crypto
            .tofu_records()
            .into_iter()
            .map(|r| (r.email, r.fingerprint))
            .collect();
        let known: HashSet<String> = crypto
            .list()
            .into_iter()
            .filter(|k| k.key.method == Method::OpenPgp)
            .map(|k| k.key.fingerprint)
            .collect();
        let changed = self.contacts.book.sync_keys(
            |e| accepted.get(&e.trim().to_ascii_lowercase()).cloned(),
            |f| known.contains(f),
        );
        if changed {
            self.contacts.save();
        }
    }

    /// **Automatisch suchen** für neue oder importierte Kontakte: Adressen ohne Schlüssel und
    /// Verweise ohne Schlüssel in der Ablage, eins nach dem anderen mit Pause (gedrosselt).
    fn contacts_background_lookup(
        &self,
        emails: Vec<String>,
        fingerprints: Vec<(String, Vec<String>)>,
    ) -> Task<Message> {
        let crypto = match &self.crypto {
            Some(c) if self.settings.crypto.auto_lookup => c.clone(),
            _ => return Task::none(),
        };
        let dirs = self.settings.crypto.directories_in_order();
        if dirs.is_empty() {
            return Task::none();
        }
        let emails: Vec<String> = emails
            .into_iter()
            .filter(|e| crypto.accepted_for(e).is_none() && crypto.offer_for(e).is_none())
            .collect();
        let fingerprints: Vec<(String, Vec<String>)> = if dirs.iter().any(|d| d.by_fingerprint()) {
            fingerprints
        } else {
            Vec::new()
        };
        if emails.is_empty() && fingerprints.is_empty() {
            return Task::none();
        }
        Task::perform(
            async move {
                for (i, email) in emails.into_iter().enumerate() {
                    if i > 0 {
                        tokio::time::sleep(BACKGROUND_PAUSE).await;
                    }
                    crypto.lookup(vec![email], dirs.clone(), false).await;
                }
                for (fpr, emails) in fingerprints {
                    tokio::time::sleep(BACKGROUND_PAUSE).await;
                    crypto.lookup_fingerprint(fpr, emails, dirs.clone()).await;
                }
            },
            |()| Message::Contacts(ContactsMsg::BackgroundLooked),
        )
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

    fn fixture(name: &str) -> Vec<u8> {
        let dir =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/crypto");
        std::fs::read(dir.join(name)).unwrap()
    }

    fn crypto(name: &str) -> Crypto {
        let dir =
            std::env::temp_dir().join(format!("franko-contact-keys-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        Crypto::open_for_tests(dir, franko_crypto::TrustAnchors::empty()).unwrap()
    }

    #[test]
    fn embedded_keys_are_imported_referenced_and_exported_again() {
        use base64::Engine as _;
        let b64 = |name: &str| base64::engine::general_purpose::STANDARD.encode(fixture(name));
        let text = format!(
            "BEGIN:VCARD\nVERSION:4.0\nFN:Ed\nEMAIL:ed@example.org\nKEY;PREF=1:data:application/pgp-keys;base64,{}\nEND:VCARD\n\
             BEGIN:VCARD\nVERSION:3.0\nFN:Rsa\nEMAIL:rsa@example.org\nKEY;TYPE=PGP;ENCODING=b:{}\nEND:VCARD\n",
            b64("pgp-ed.pub.gpg"),
            b64("pgp-rsa.pub.gpg"),
        );
        let crypto = crypto("import");
        let (book, _) = AddressBook::parse(&text);
        let mut list = book.contacts;
        assert_eq!(take_embedded(&crypto, &mut list), 2);
        for c in &list {
            assert!(c.embedded.is_empty());
            assert_eq!(c.keys.len(), 1, "{}", c.name);
            let accepted = crypto.accepted_for(&c.emails[0]).unwrap();
            assert_eq!(
                accepted.fingerprint, c.keys[0],
                "wie ein Import von Hand angenommen"
            );
            assert_eq!(accepted.source, KeySource::Import);
        }
        let book = AddressBook { contacts: list };
        // contacts.vcf: nur der Verweis.
        let saved = book.to_vcard();
        for c in &book.contacts {
            assert!(
                saved.contains(&format!("KEY;PREF=1:openpgp4fpr:{}\r\n", c.keys[0])),
                "{saved}"
            );
        }
        assert!(!saved.contains("data:"));
        // Mit Schlüsseln exportiert: in einer leeren Ablage wieder dieselben Schlüssel.
        let exported = book.to_vcard_with_keys(|f| crypto.export_binary(f));
        let other = crypto_two();
        let (again, _) = AddressBook::parse(&exported);
        let mut again = again.contacts;
        assert_eq!(take_embedded(&other, &mut again), 2);
        let fprs = |b: &[Contact]| b.iter().map(|c| c.keys.clone()).collect::<Vec<_>>();
        assert_eq!(fprs(&again), fprs(&book.contacts));
    }

    fn crypto_two() -> Crypto {
        crypto("export")
    }

    #[test]
    fn key_rows_show_accepted_offered_and_missing_keys() {
        let crypto = crypto("rows");
        let ed = crypto.import_public(&fixture("pgp-ed.pub.asc")).unwrap()[0].clone();
        let mut contact = Contact::new("Ed", "ed@example.org");
        contact.emails.push("ed@work.example".into());
        contact.keys = vec![ed.clone(), "AB".repeat(20)];
        let rows = key_rows(&contact, &crypto);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].fingerprint, ed);
        assert_eq!(rows[0].state, KeyState::Accepted);
        assert_eq!(rows[0].emails, ["ed@example.org"]);
        assert_eq!(rows[1].state, KeyState::Missing);
        // Entfernen löst die Zuordnung, Rückgängig stellt sie wieder her.
        let records = crypto.unlink(&contact.emails, &ed).unwrap();
        assert_eq!(records.len(), 1);
        assert!(crypto.accepted_for("ed@example.org").is_none());
        crypto.relink(records).unwrap();
        assert_eq!(
            crypto.accepted_for("ed@example.org").unwrap().fingerprint,
            ed
        );
    }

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
