# M08 – Aktionen

**Ziel:** Mails lassen sich schnell ordnen – per Aktionsleiste, eigenen Verschiebe-Knöpfen, Drag & Drop, Tastatur und Kontextmenü –, und alles ist rückgängig zu machen.

**Voraussetzungen:** M07, ADR 0006 (Drag & Drop, eigener Code) · **Konzept:** Aktionen und Bedienung

## Umfang

- Aktionen in `franko-core` als Befehle mit Umkehrung (Undo-Stapel): verschieben, kopieren, löschen (in Papierkorb), endgültig löschen, gelesen, markieren, Spam/Kein Spam.
- IMAP: `MOVE`, sonst `COPY` + `\Deleted` + `UID EXPUNGE`; Offline-Warteschlange; Konflikte (Mail schon weg) still verwerfen.
- Spam-Knopf: in Spam-Rolle des jeweiligen Kontos, Keyword `$Junk` setzen, `$NotJunk` entfernen; in der Spam-Rolle wird er zu „Kein Spam“.
- Verschiebe-Knöpfe: Konfiguration (Bezeichnung, Icon aus Lucide-Auswahl, Ziel Rolle oder konkreter Ordner, Verschieben/Kopieren, optional als gelesen markieren, Kürzel Alt+1…9), Überlauf ins „…“-Menü, ausgegraut bei Fremdkonto-Ordner.
- Mehrfachauswahl (Strg/Cmd+Klick, Shift+Klick, Strg/Cmd+A, Shift+Pfeil); Vorschau zeigt „N Nachrichten ausgewählt“.
- Drag & Drop: Mails auf Ordner/Rollen (Strg bzw. Alt = kopieren), zwischen Konten mit Rückfrage, Ordner im Baum umhängen; Drag-Abbild mit Anzahl.
- Kontextmenü auf Mail und Ordner; Ordneraktionen (anlegen, umbenennen, löschen, abonnieren, alle gelesen, Spam/Papierkorb leeren).
- Rückgängig-Leiste unten (8 s) + Strg/Cmd+Z; Rückfrage nur bei endgültigem Löschen und Konto-übergreifendem Verschieben.
- Tastenkürzel laut Konzept, frei belegbar (Speicherung in den Einstellungen).

## Abnahmekriterien

- [ ] Jede Aktion ist einzeln und als Mehrfachauswahl per Integrationstest abgedeckt, mit und ohne `MOVE`.
- [ ] Spam im gemeinsamen Posteingang verschiebt jede Mail in den Spam ihres Kontos und setzt `$Junk` (Integration).
- [ ] Rückgängig stellt nach Verschieben, Löschen und Spam den vorherigen Zustand am Server wieder her (Integration).
- [ ] Verschiebe-Knopf mit Ziel-Rolle funktioniert über Konten hinweg; mit konkretem Ordner ist er für Mails anderer Konten ausgegraut (UI-Test).
- [ ] Offline ausgeführte Aktionen werden nach Wiederverbindung genau einmal ausgeführt (Integration).
- [ ] Alle Standard-Tastenkürzel lösen die richtige Aktion aus; Umbelegung bleibt nach Neustart erhalten (UI-Test).
- [ ] Drag & Drop auf Rolle schreibt ins Default-Ziel (UI-Test + Integration).

## Tests

Unit (Undo-Stapel, Befehle), Integration (Dovecot mit/ohne MOVE), UI-Headless (Tastatur, Auswahl, Knöpfe).

## Anwenderhilfe

`ordnen/aktionen.md`, `ordnen/verschiebe-knoepfe.md`, `referenz/tastenkuerzel.md`.

## Offene Punkte
