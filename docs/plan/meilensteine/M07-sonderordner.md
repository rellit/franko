# M07 – Sonderordner-Rollen & gemeinsamer Posteingang

**Ziel:** Rollen fassen beliebig viele Quellordner zusammen und schreiben ins Default-Ziel; der gemeinsame Posteingang zeigt alle Konten.

**Voraussetzungen:** M03, M04 · **Konzept:** Ordnerbaum und Sonderordner (mit Diagramm)

## Umfang

- Rollen in `franko-core`: Posteingang, Entwürfe, Gesendet, Archiv, Spam, Papierkorb; pro Konto Liste von Quellordnern + genau ein Default-Ziel.
- Automatische Zuordnung: Special-Use-Attribute → zugeordnet, erster wird Default; Namens-Heuristik (mehrsprachige Liste, erweiterbar) → nur Vorschlag, nie Default.
- Einstellungsseite „Sonderordner“ nach `docs/design/screens/franko-sonderordner.png` (Checkbox je Ordner, Radio für Default, Herkunft).
- Opt-in: Default am Server als Special-Use setzen (CREATE-SPECIAL-USE oder METADATA).
- Baum: Bereich „Gemeinsam“ (Posteingang aller Konten; weitere Rollen wählbar), pro Konto Rollen in fester Reihenfolge, zugeordnete Ordner nicht doppelt (abschaltbar), Ebenen-Symbol bei mehreren Quellen.
- Liste in Rollen mit mehreren Quellen: Quellordner-Label bzw. Spalte „Ordner“ im Layout untereinander.

## Abnahmekriterien

- [x] Server mit `Sent` (`\Sent`) und `Gesendet`: Rolle Gesendet zeigt Mails aus beiden; `Sent` ist Default; `Gesendet` ist Vorschlag und nach Anhaken Quelle (Integration). – `franko-imap/tests/dovecot_sync.rs::dovecot_sent_and_gesendet_form_one_role`; in der Oberfläche (Liste, Etikett, Ziel bleibt) `franko-app/tests/roles.rs::role_with_two_sources_counter_and_tree`; Regeln `franko-core/src/roles/tests.rs::server_folder_is_target_name_is_suggestion`.
- [x] Ohne SPECIAL-USE-Unterstützung greift die Namens-Heuristik und setzt nie automatisch ein Default ohne Bestätigung, außer es gibt genau einen Kandidaten (Unit). – `roles/tests.rs::without_special_use_names_only_suggest`.
- [x] Verschieben in eine Rolle landet im Default-Ziel (Integration, vorbereitet für M08). – Das Ziel jeder Rolle gegen Dovecot in `dovecot_sent_and_gesendet_form_one_role`, in der App `roles.rs::move_target_of_a_role_is_the_default` (`AccountRoles::target`). Das Verschieben selbst kommt mit M08 („Drag & Drop auf Rolle schreibt ins Default-Ziel“).
- [x] Ungelesen-Zähler der Rolle = Summe der Quellen. – `franko-app/src/folders.rs::tests::role_tree_and_counter_sum`; im Ordnerbaum `roles.rs::role_with_two_sources_counter_and_tree`.
- [x] Gemeinsamer Posteingang zeigt Mails aller Konten mit Kontostreifen, sortiert nach Datum. – `roles.rs::shared_inbox_spans_accounts_sorted_by_date` (zwei Mock-Server, Zeilen abwechselnd nach Datum, Konto je Zeile).
- [x] Opt-in „am Server markieren“ setzt das Attribut nur bei Zustimmung (Integration, Server-Zustand prüfen). – `roles.rs::mark_on_server_only_with_consent` (App gegen Mock-Server mit METADATA, Zustand per `MockServer::special_use`; ohne METADATA gesperrt), Warteschlange `franko-imap/tests/sync.rs::special_use_is_set_via_metadata_only_when_supported`. Nicht gegen Dovecot, siehe Offene Punkte.

## Tests

Unit (Zuordnung, Heuristik), Integration (Dovecot mit Doppelordnern), UI-Headless (Einstellungsseite).

## Anwenderhilfe

`ordnen/sonderordner.md`.

## Offene Punkte

- **Markieren am Server nur per METADATA** (`SETMETADATA … /private/specialuse`, RFC 6154 Abschnitt 4). CREATE-SPECIAL-USE wirkt nur beim Anlegen eines Ordners und hilft für vorhandene Ziele nicht; es kommt mit „Neuer Ordner“ (M08) infrage. Die Seite sperrt die Option ohne METADATA („Dein Server unterstützt das nicht.“). Das Mockup nennt CREATE-SPECIAL-USE – Hinweistext angepasst.
- **Nicht gegen Dovecot getestet:** Die Testinstanz hat kein METADATA (bräuchte `mail_attribute`-Dict), und Dovecot 2.4 lässt `/private/specialuse` vorhandener Ordner nicht ändern (Attribut nur lesbar, kommt aus der Konfiguration). Das Opt-in ist deshalb gegen den Mock-Server mit dessen Zustand geprüft.
- **Beschriftungen nach Hilfe statt Mockup:** Spalte und Text sagen „Ziel“/„Standardziel“ (Hilfe) statt „Default“/„Default-Ziel“ (Mockup); die Option heißt wie in der Hilfe „Standardziele auch am Server markieren“. „Weiteren Ordner einer Rolle zuordnen“ wie im Mockup, als Zeile mit Rolle, Ordner und **Zuordnen** (Hilfe und HILFE-ANNAHMEN angepasst; dort stand „Ordner hinzufügen“).
- **Einstellungsfenster:** Unter KONTEN steht je Konto nur „Sonderordner“; die übrigen Kontoseiten des Mockups (Server & Anmeldung, Identitäten, Synchronisation) und „Konto hinzufügen“ kommen mit M14.
- **Spalte „Ordner“** im Layout untereinander bzw. einzeilig gibt es erst mit den Listen-Layouts (M14); bis dahin zeigt das Etikett in der Zeile den Quellordner, sobald eine Ansicht mehrere Ordner eines Kontos zusammenfasst.
- **Ordnerverwaltung** (Neuer Unterordner, Umbenennen, Löschen, Abonnieren, Leeren, Ordner umhängen) steht in der Hilfe unter „Ordner verwalten“, ist aber nicht Teil von M07; sie kommt mit den Aktionen (M08).
- **Gemeinsame Rollen** stehen in der Reihenfolge, in der sie angehakt wurden (Vorgabe Gesendet, Entwürfe wie bisher).
