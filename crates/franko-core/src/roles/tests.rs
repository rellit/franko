#![allow(clippy::unwrap_used)]

use super::*;

fn f<'a>(name: &'a str, special: Option<&'a str>) -> FolderRef<'a> {
    FolderRef {
        name,
        delimiter: Some('/'),
        special_use: special,
        selectable: true,
    }
}

fn role(all: &[Resolved], role: SpecialRole) -> &Resolved {
    all.iter().find(|r| r.role == role).unwrap()
}

fn sources(r: &Resolved) -> Vec<&str> {
    r.sources().collect()
}

fn origin(r: &Resolved, name: &str) -> Origin {
    r.candidates.iter().find(|c| c.name == name).unwrap().origin
}

/// Kriterium (vorbereitend, Unit): `Sent` mit `\Sent` und `Gesendet` ohne Attribut: `Sent` ist
/// Quelle und Ziel, `Gesendet` Vorschlag; nach dem Anhaken Quelle, Ziel bleibt `Sent`.
#[test]
fn server_folder_is_target_name_is_suggestion() {
    let folders = [
        f("INBOX", None),
        f("Sent", Some("\\Sent")),
        f("Gesendet", None),
    ];
    let mut settings = FolderSettings::default();
    let all = resolve(&folders, &settings);
    let sent = role(&all, SpecialRole::Sent);
    assert_eq!(sources(sent), ["Sent"]);
    assert_eq!(sent.target.as_deref(), Some("Sent"));
    assert_eq!(origin(sent, "Sent"), Origin::Server);
    assert_eq!(origin(sent, "Gesendet"), Origin::Suggestion);

    settings.set_source(sent, "Gesendet", true);
    let all = resolve(&folders, &settings);
    let sent = role(&all, SpecialRole::Sent);
    assert_eq!(sources(sent), ["Sent", "Gesendet"]);
    assert_eq!(
        sent.target.as_deref(),
        Some("Sent"),
        "Vorschlag wird nie Ziel"
    );

    // Ziel umstellen, Server-Ordner abwählen.
    settings.set_target(sent, "Gesendet");
    let all = resolve(&folders, &settings);
    let sent = role(&all, SpecialRole::Sent);
    assert_eq!(sent.target.as_deref(), Some("Gesendet"));
    settings.set_source(sent, "Sent", false);
    let all = resolve(&folders, &settings);
    assert_eq!(sources(role(&all, SpecialRole::Sent)), ["Gesendet"]);
}

/// Kriterium: Ohne SPECIAL-USE greift die Namens-Heuristik und setzt nie automatisch ein
/// Standardziel ohne Bestätigung – außer es gibt genau einen Kandidaten.
#[test]
fn without_special_use_names_only_suggest() {
    let folders = [
        f("INBOX", None),
        f("Sent", None),
        f("Gesendet", None),
        f("Entw&APw-rfe", None),
        f("Papierkorb", None),
        f("Deleted Items", None),
        f("Projekte", None),
    ];
    let mut settings = FolderSettings::default();
    let all = resolve(&folders, &settings);

    // Zwei Kandidaten: weder Quelle noch Ziel, bis der Nutzer wählt.
    let sent = role(&all, SpecialRole::Sent);
    assert!(sources(sent).is_empty());
    assert_eq!(sent.target, None);
    assert!(sent.needs_choice());
    let trash = role(&all, SpecialRole::Trash);
    assert_eq!(trash.target, None);

    // Genau ein Kandidat („Entwürfe“, mUTF-7): gilt als Quelle und Ziel.
    let drafts = role(&all, SpecialRole::Drafts);
    assert_eq!(sources(drafts), ["Entw&APw-rfe"]);
    assert_eq!(drafts.target.as_deref(), Some("Entw&APw-rfe"));
    assert_eq!(origin(drafts, "Entw&APw-rfe"), Origin::Suggestion);

    // Keine Kandidaten: nichts.
    let archive = role(&all, SpecialRole::Archive);
    assert!(archive.candidates.is_empty() && archive.target.is_none());

    // Bestätigen: einen von zweien anhaken → einzige Quelle, damit Ziel.
    settings.set_source(sent, "Gesendet", true);
    let all = resolve(&folders, &settings);
    let sent = role(&all, SpecialRole::Sent);
    assert_eq!(sources(sent), ["Gesendet"]);
    assert_eq!(sent.target.as_deref(), Some("Gesendet"));
    // Beide angehakt: kein Ziel ohne Wahl.
    settings.set_source(sent, "Sent", true);
    let all = resolve(&folders, &settings);
    let sent = role(&all, SpecialRole::Sent);
    assert_eq!(sources(sent), ["Sent", "Gesendet"]);
    assert_eq!(sent.target, None);
    settings.set_target(sent, "Sent");
    let all = resolve(&folders, &settings);
    assert_eq!(
        role(&all, SpecialRole::Sent).target.as_deref(),
        Some("Sent")
    );

    // Den einzigen Vorschlag abwählen: bleibt abgewählt.
    let drafts = role(&all, SpecialRole::Drafts).clone();
    settings.set_source(&drafts, "Entw&APw-rfe", false);
    let all = resolve(&folders, &settings);
    let drafts = role(&all, SpecialRole::Drafts);
    assert!(sources(drafts).is_empty() && drafts.target.is_none());
    settings.set_source(drafts, "Entw&APw-rfe", true);
    assert!(settings.drafts.removed.is_empty() && settings.drafts.added.is_empty());
}

#[test]
fn first_server_folder_is_target_and_any_folder_can_be_added() {
    let folders = [
        f("INBOX", None),
        f("Junk", Some("\\Junk")),
        f("Spam", Some("\\Junk")),
        f("Kunden/Spam", None),
        f("Rechnungen", None),
    ];
    let mut settings = FolderSettings::default();
    let all = resolve(&folders, &settings);
    let junk = role(&all, SpecialRole::Junk);
    assert_eq!(sources(junk), ["Junk", "Spam"], "mehrere Server-Ordner");
    assert_eq!(junk.target.as_deref(), Some("Junk"));
    assert!(
        !junk.candidates.iter().any(|c| c.name == "Kunden/Spam"),
        "nur oberste Ebene ist Vorschlag"
    );

    // Archiv: beliebigen Ordner zuordnen.
    let archive = role(&all, SpecialRole::Archive).clone();
    settings.set_source(&archive, "Rechnungen", true);
    let all = resolve(&folders, &settings);
    let archive = role(&all, SpecialRole::Archive);
    assert_eq!(origin(archive, "Rechnungen"), Origin::Added);
    assert_eq!(archive.target.as_deref(), Some("Rechnungen"));
    // Abhaken entfernt den Eintrag wieder.
    settings.set_source(archive, "Rechnungen", false);
    assert!(settings.archive.added.is_empty());
}

#[test]
fn a_folder_belongs_to_one_role_and_inbox_to_none() {
    let folders = [
        f("INBOX", Some("\\Trash")),
        f("Archive", Some("\\Sent")),
        f("Archiv", None),
        f("INBOX/Sent", None),
        FolderRef {
            selectable: false,
            ..f("Trash", None)
        },
    ];
    let all = resolve(&folders, &FolderSettings::default());
    assert_eq!(sources(role(&all, SpecialRole::Sent)), ["Archive"]);
    // „Archive“ gehört dem Server nach zu Gesendet; „Archiv“ ist einziger Vorschlag.
    assert_eq!(sources(role(&all, SpecialRole::Archive)), ["Archiv"]);
    assert!(
        role(&all, SpecialRole::Sent)
            .candidates
            .iter()
            .any(|c| c.name == "INBOX/Sent"),
        "INBOX.Sent-Stil wird vorgeschlagen"
    );
    let trash = role(&all, SpecialRole::Trash);
    assert!(trash.candidates.is_empty(), "INBOX und nicht wählbare nie");
}

#[test]
fn names_belong_to_one_role_and_attributes_roundtrip() {
    for a in SpecialRole::ALL {
        assert_eq!(SpecialRole::from_attribute(a.attribute()), Some(a));
        for b in SpecialRole::ALL {
            if a != b {
                for name in a.names() {
                    assert!(!b.names().contains(name), "{name} doppelt");
                }
            }
        }
        for name in a.names() {
            assert_eq!(*name, name.to_lowercase());
        }
    }
    assert_eq!(
        SpecialRole::from_attribute("\\sent"),
        Some(SpecialRole::Sent)
    );
    assert!(SpecialRole::Junk.matches_name("Junk-E-Mail", Some('/')));
    assert!(SpecialRole::Trash.matches_name("Gel&APY-schte Elemente", Some('/')));
    assert!(SpecialRole::Sent.matches_name("INBOX.Sent", Some('.')));
    assert!(!SpecialRole::Sent.matches_name("INBOX.Alt.Sent", Some('.')));
}

#[test]
fn settings_roundtrip_and_default() {
    let mut s = FolderSettings::default();
    assert!(s.hide_assigned && !s.mark_on_server && !s.show_all);
    s.sent.added.push("Gesendet".into());
    s.sent.target = Some("Sent".into());
    let text = toml::to_string(&s).unwrap();
    assert!(text.contains("hide-assigned"), "{text}");
    let back: FolderSettings = toml::from_str(&text).unwrap();
    assert_eq!(back, s);
    let empty: FolderSettings = toml::from_str("").unwrap();
    assert_eq!(empty, FolderSettings::default());
}
