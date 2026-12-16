# 0015 – Kontakte: kleines Adressbuch und Adressbücher des Systems

- **Status:** angenommen (lokale Kontakte, vCard); vorgeschlagen (Adressbücher des Systems)
- **Datum:** 2026-12-16
- **Meilenstein:** nach M10 (Wunsch des Maintainers)

## Kontext

Das Konzept sah für V1 nur die Autovervollständigung aus gesehenen Adressen vor, ausdrücklich kein Adressbuch. Der
Maintainer möchte trotzdem Namen mit Adressen „und dem Nötigsten“ speichern und beim Schreiben, Antworten und
Weiterleiten übernehmen können – ohne Kontaktverwaltung zu werden. Adressbücher des Systems sollen, wo sie per API
erreichbar sind, eingebunden werden.

## Optionen: Ablage

| Option | Vorteile | Nachteile | Lizenz |
| --- | --- | --- | --- |
| Tabelle im Cache (SQLite) | schnell | Cache ist wegwerfbar, Daten wären nicht portabel | – |
| **Eine vCard-Datei `contacts.vcf` im Datenordner** | lesbar, mit jedem Programm austauschbar, Export = Datei kopieren | ganze Datei schreiben bei Änderung (bei wenigen hundert Kontakten egal) | – |

## Optionen: Adressbücher des Systems (Recherche 2026-12-16)

| System | Weg | Bewertung |
| --- | --- | --- |
| Linux (GNOME) | Evolution Data Server über D-Bus (`…dataserver.Sources5`, `AddressBookFactory`, `AddressBook10.GetContactList`) mit `zbus` (MIT, steckt über Iced schon im Baum) | machbar; die D-Bus-Schnittstelle ist intern und versioniert (Namen ändern sich bei Schnittstellenänderungen) – also fest auf die bekannten Namen, bei Fehlern still nichts |
| Linux (KDE) | Akonadi hat keine D-Bus-Abfrage für Kontakte; das Standard-Adressbuch ist ein vCard-Ordner `~/.local/share/contacts/` | über den vCard-Ordner machbar |
| macOS | Contacts-Framework mit `objc2-contacts` (Zlib/Apache-2.0/MIT) | machbar, braucht `NSContactsUsageDescription` im Info.plist des App-Bundles; unsignierte Builds verlieren die Freigabe bei jedem Update (TCC) – erst mit dem Bundle aus M15 sinnvoll |
| Windows | `Windows.ApplicationModel.Contacts` | nicht machbar: braucht Paket-Identität (MSIX) und die Fähigkeit `contacts`; die Kontakte-App ist seit Ende 2024 eingestellt |

## Entscheidung

Franko führt ein kleines Adressbuch: Name, eine oder mehrere Adressen, eine Notiz. Es liegt als vCard 4.0 in
`contacts.vcf` im Datenordner, lässt sich unter **Einstellungen → Kontakte** bearbeiten, aus `.vcf`-Dateien
importieren und als `.vcf` exportieren. Im Mailkopf übernimmt **Zu Kontakten hinzufügen** den Absender. Beim
Schreiben schlägt Franko zuerst Kontakte vor, dann gesehene Adressen. Adressbücher des Systems: Linux über Evolution
Data Server und den KDE-vCard-Ordner, nur lesend; macOS mit dem App-Bundle aus M15; Windows nicht.

## Folgen

- Konzept: Zeile „Kontakte“ im Umfang angepasst.
- Eigener vCard-Leser und -Schreiber in `franko-core` (FN, N, EMAIL, NOTE, UID; Zeilenfaltung, Escapes,
  Quoted-Printable aus vCard 2.1) statt einer Crate: `vcard4` liest kein 2.1, `calcard` ist nach AGPL umgezogen.
- Hilfe: neue Seite `schreiben/kontakte.md`.
