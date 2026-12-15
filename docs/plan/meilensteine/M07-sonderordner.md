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

- [ ] Server mit `Sent` (`\Sent`) und `Gesendet`: Rolle Gesendet zeigt Mails aus beiden; `Sent` ist Default; `Gesendet` ist Vorschlag und nach Anhaken Quelle (Integration).
- [ ] Ohne SPECIAL-USE-Unterstützung greift die Namens-Heuristik und setzt nie automatisch ein Default ohne Bestätigung, außer es gibt genau einen Kandidaten (Unit).
- [ ] Verschieben in eine Rolle landet im Default-Ziel (Integration, vorbereitet für M08).
- [ ] Ungelesen-Zähler der Rolle = Summe der Quellen.
- [ ] Gemeinsamer Posteingang zeigt Mails aller Konten mit Kontostreifen, sortiert nach Datum.
- [ ] Opt-in „am Server markieren“ setzt das Attribut nur bei Zustimmung (Integration, Server-Zustand prüfen).

## Tests

Unit (Zuordnung, Heuristik), Integration (Dovecot mit Doppelordnern), UI-Headless (Einstellungsseite).

## Anwenderhilfe

`ordnen/sonderordner.md`.

## Offene Punkte
