//! Adressbücher des Systems (ADR 0015), nur lesend.
//!
//! - Linux/GNOME: Evolution Data Server über D-Bus. Die Schnittstelle ist intern und trägt eine
//!   Versionsnummer im Busnamen (`…Sources5`, `…AddressBook10`); Franko nimmt die höchste
//!   vorhandene und gibt bei jedem Fehler still auf.
//! - Linux/KDE: Das Standard-Adressbuch ist ein Ordner mit vCards (`~/.local/share/contacts`).
//! - macOS folgt mit dem App-Bundle (Freigabe über TCC), Windows geht ohne Paket-Identität nicht.
//!
//! Die Kontakte landen nicht in `contacts.vcf`; sie ergänzen nur die Vorschläge beim Schreiben.

use std::path::Path;

use franko_core::contacts::{AddressBook, Contact};

/// Gelesene Kontakte und woher sie kommen.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SystemContacts {
    pub contacts: Vec<Contact>,
    /// Gefundene Quellen (für die Einstellungen), z. B. „GNOME“, „KDE“.
    pub sources: Vec<&'static str>,
}

/// Liest alle erreichbaren Adressbücher des Systems.
pub async fn load() -> SystemContacts {
    #[cfg(target_os = "linux")]
    let found = linux::load().await;
    // Windows und macOS: noch keine Quelle (siehe Einstellungen → Kontakte).
    #[cfg(not(target_os = "linux"))]
    let found = SystemContacts::default();
    merge(found)
}

/// Fasst Kontakte mit gleicher Adresse zusammen (dieselbe Person in zwei Quellen).
fn merge(found: SystemContacts) -> SystemContacts {
    let mut book = AddressBook::default();
    book.import(found.contacts, 0);
    SystemContacts {
        contacts: book.contacts,
        sources: found.sources,
    }
}

/// Liest alle `.vcf`-Dateien eines Ordners (zwei Ebenen tief, höchstens 20.000 Dateien).
pub fn read_vcard_dir(dir: &Path) -> Vec<Contact> {
    const MAX_FILES: usize = 20_000;
    let mut out = Vec::new();
    let mut files = 0;
    let mut stack = vec![(dir.to_path_buf(), 0)];
    while let Some((dir, depth)) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_dir() && depth < 2 {
                stack.push((path, depth + 1));
            } else if kind.is_file()
                && path
                    .extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case("vcf"))
            {
                files += 1;
                if files > MAX_FILES {
                    return out;
                }
                if let Ok(text) = std::fs::read_to_string(&path) {
                    out.extend(AddressBook::parse(&text).0.contacts);
                }
            }
        }
    }
    out
}

/// Ist die Quelle (Schlüsseldatei aus `Source.Data`) ein eingeschaltetes Adressbuch, das sich
/// ohne Netzsuche lesen lässt? LDAP-Verzeichnisse liefern nur Suchtreffer, nicht alles.
pub fn readable_address_book(data: &str) -> bool {
    let mut section = "";
    let mut is_book = false;
    let mut enabled = true;
    let mut backend = "";
    for line in data.lines() {
        let line = line.trim();
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            section = name;
            if section == "Address Book" {
                is_book = true;
            }
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        match (section, key.trim()) {
            ("Data Source", "Enabled") => enabled = value.trim() != "false",
            ("Address Book", "BackendName") => backend = value.trim(),
            _ => {}
        }
    }
    is_book && enabled && backend != "ldap"
}

/// Höchste Version eines versionierten Busnamens (`…AddressBook10` vor `…AddressBook9`).
pub fn newest<'a>(names: impl IntoIterator<Item = &'a str>, prefix: &str) -> Option<&'a str> {
    names
        .into_iter()
        .filter_map(|n| {
            let version: u32 = n.strip_prefix(prefix)?.parse().ok()?;
            Some((version, n))
        })
        .max_by_key(|(v, _)| *v)
        .map(|(_, n)| n)
}

#[cfg(target_os = "linux")]
mod linux {
    use std::collections::HashMap;
    use std::path::PathBuf;

    use zbus::Connection;
    use zbus::zvariant::{OwnedObjectPath, OwnedValue};

    use super::{AddressBook, SystemContacts, read_vcard_dir};

    /// GNOME (Evolution Data Server) und KDE (vCard-Ordner von Akonadi).
    pub async fn load() -> SystemContacts {
        use std::time::Duration;
        let mut out = SystemContacts::default();
        match tokio::time::timeout(Duration::from_secs(10), eds()).await {
            Ok(Ok(vcards)) => {
                out.sources.push("GNOME");
                for card in vcards {
                    out.contacts.extend(AddressBook::parse(&card).0.contacts);
                }
            }
            Ok(Err(e)) => tracing::debug!("Evolution Data Server nicht erreichbar: {e}"),
            Err(_) => tracing::debug!("Evolution Data Server antwortet nicht"),
        }
        if let Some(dir) = kde_dir()
            && dir.is_dir()
        {
            out.sources.push("KDE");
            out.contacts.extend(read_vcard_dir(&dir));
        }
        out
    }

    const SOURCES: &str = "org.gnome.evolution.dataserver.Sources";
    const BOOKS: &str = "org.gnome.evolution.dataserver.AddressBook";
    const SOURCE_IFACE: &str = "org.gnome.evolution.dataserver.Source";
    const FACTORY_IFACE: &str = "org.gnome.evolution.dataserver.AddressBookFactory";
    const BOOK_IFACE: &str = "org.gnome.evolution.dataserver.AddressBook";

    /// Das KDE-Adressbuch: `$XDG_DATA_HOME/contacts`.
    pub fn kde_dir() -> Option<PathBuf> {
        use etcetera::BaseStrategy as _;
        let xdg = etcetera::base_strategy::Xdg::new().ok()?;
        Some(xdg.data_dir().join("contacts"))
    }

    async fn bus_names(conn: &Connection) -> zbus::Result<Vec<String>> {
        let mut names = Vec::new();
        for method in ["ListNames", "ListActivatableNames"] {
            let reply = conn
                .call_method(
                    Some("org.freedesktop.DBus"),
                    "/org/freedesktop/DBus",
                    Some("org.freedesktop.DBus"),
                    method,
                    &(),
                )
                .await?;
            names.extend(reply.body().deserialize::<Vec<String>>()?);
        }
        Ok(names)
    }

    /// Alle vCards mit Adresse aus allen eingeschalteten Adressbüchern.
    pub async fn eds() -> zbus::Result<Vec<String>> {
        let conn = Connection::session().await?;
        let names = bus_names(&conn).await?;
        let missing = || zbus::Error::Failure("Evolution Data Server fehlt".into());
        let sources = super::newest(names.iter().map(String::as_str), SOURCES)
            .ok_or_else(missing)?
            .to_owned();
        let books = super::newest(names.iter().map(String::as_str), BOOKS)
            .ok_or_else(missing)?
            .to_owned();

        let reply = conn
            .call_method(
                Some(sources.as_str()),
                "/org/gnome/evolution/dataserver/SourceManager",
                Some("org.freedesktop.DBus.ObjectManager"),
                "GetManagedObjects",
                &(),
            )
            .await?;
        let objects: HashMap<OwnedObjectPath, HashMap<String, HashMap<String, OwnedValue>>> =
            reply.body().deserialize()?;
        let mut uids = Vec::new();
        for interfaces in objects.values() {
            let Some(props) = interfaces.get(SOURCE_IFACE) else {
                continue;
            };
            let text = |key: &str| props.get(key).and_then(|v| <&str>::try_from(&**v).ok());
            if let (Some(uid), Some(data)) = (text("UID"), text("Data"))
                && super::readable_address_book(data)
            {
                uids.push(uid.to_owned());
            }
        }
        uids.sort();

        let mut vcards = Vec::new();
        for uid in uids {
            let Ok(reply) = conn
                .call_method(
                    Some(books.as_str()),
                    "/org/gnome/evolution/dataserver/AddressBookFactory",
                    Some(FACTORY_IFACE),
                    "OpenAddressBook",
                    &(uid.as_str(),),
                )
                .await
            else {
                continue;
            };
            let Ok((path, bus)) = reply.body().deserialize::<(String, String)>() else {
                continue;
            };
            let call = |method: &'static str, query: Option<&'static str>| {
                let (bus, path, conn) = (bus.clone(), path.clone(), conn.clone());
                async move {
                    match query {
                        Some(q) => {
                            conn.call_method(
                                Some(bus.as_str()),
                                path.as_str(),
                                Some(BOOK_IFACE),
                                method,
                                &(q,),
                            )
                            .await
                        }
                        None => {
                            conn.call_method(
                                Some(bus.as_str()),
                                path.as_str(),
                                Some(BOOK_IFACE),
                                method,
                                &(),
                            )
                            .await
                        }
                    }
                }
            };
            if call("Open", None).await.is_ok()
                && let Ok(reply) = call("GetContactList", Some(r#"(exists "email")"#)).await
                && let Ok(list) = reply.body().deserialize::<Vec<String>>()
            {
                vcards.extend(list);
            }
            let _ = call("Close", None).await;
        }
        Ok(vcards)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_enabled_address_books_without_ldap() {
        let local = "[Data Source]\nDisplayName=Persönlich\nEnabled=true\nParent=local-stub\n\n[Address Book]\nBackendName=local\n";
        assert!(readable_address_book(local));
        let off = "[Data Source]\nEnabled=false\n[Address Book]\nBackendName=carddav\n";
        assert!(!readable_address_book(off));
        let ldap = "[Data Source]\nEnabled=true\n[Address Book]\nBackendName=ldap\n";
        assert!(!readable_address_book(ldap));
        let calendar = "[Data Source]\nEnabled=true\n[Calendar]\nBackendName=local\n";
        assert!(!readable_address_book(calendar));
    }

    #[test]
    fn newest_versioned_bus_name() {
        let names = [
            "org.gnome.evolution.dataserver.AddressBook9",
            "org.gnome.evolution.dataserver.AddressBook10",
            "org.gnome.evolution.dataserver.AddressBookX",
            "org.gnome.evolution.dataserver.Sources5",
        ];
        assert_eq!(
            newest(names, "org.gnome.evolution.dataserver.AddressBook"),
            Some("org.gnome.evolution.dataserver.AddressBook10")
        );
        assert_eq!(
            newest(names, "org.gnome.evolution.dataserver.Calendar"),
            None
        );
    }

    #[test]
    fn vcard_folder_two_levels_deep() {
        let dir = std::env::temp_dir().join(format!("franko-kde-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("a/b/c")).unwrap();
        let card = |name: &str| {
            format!("BEGIN:VCARD\nVERSION:3.0\nFN:{name}\nEMAIL:{name}@example.org\nEND:VCARD\n")
        };
        std::fs::write(dir.join("one.vcf"), card("one")).unwrap();
        std::fs::write(dir.join("a/two.VCF"), card("two")).unwrap();
        std::fs::write(dir.join("a/b/three.vcf"), card("three")).unwrap();
        std::fs::write(dir.join("a/b/c/deep.vcf"), card("deep")).unwrap();
        std::fs::write(dir.join("notes.txt"), card("txt")).unwrap();
        let mut names: Vec<String> = read_vcard_dir(&dir).into_iter().map(|c| c.name).collect();
        names.sort();
        assert_eq!(names, ["one", "three", "two"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn same_address_from_two_sources_is_one_contact() {
        let found = SystemContacts {
            contacts: vec![
                Contact::new("Anna Smith", "anna@example.org"),
                Contact::new("", "ANNA@example.org"),
            ],
            sources: vec!["GNOME", "KDE"],
        };
        let merged = merge(found);
        assert_eq!(merged.contacts.len(), 1);
        assert_eq!(merged.contacts[0].name, "Anna Smith");
    }
}

/// Liest die echten Adressbücher dieses Rechners und nennt nur Anzahlen (keine Namen):
/// `cargo test -p franko-app --lib system_contacts::live -- --ignored --nocapture`
#[cfg(test)]
mod live {
    #[test]
    #[ignore = "liest die Adressbücher des Systems"]
    fn counts_only() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        let found = rt.block_on(super::load());
        let addresses: usize = found.contacts.iter().map(|c| c.emails.len()).sum();
        println!(
            "Quellen: {:?}, Kontakte: {}, Adressen: {addresses}",
            found.sources,
            found.contacts.len()
        );
    }
}
