# Tastatur-Checkliste Hauptansicht (M14)

Abnahmekriterium M14: „Alle Funktionen der Hauptansicht sind ohne Maus erreichbar.“ Stand aus dem
Code (`app.rs` `key`/`main_key`, `franko_core::keys`) und den Tests (`tests/actions.rs`,
`tests/layout.rs`, `tests/desktop.rs`); von Hand je Plattform abzuhaken.

| Funktion | Weg ohne Maus | Stand |
| --- | --- | --- |
| Bereich wechseln (Ordner, Liste, Vorschau) | Tab / Shift+Tab, ausgeblendete Bereiche übersprungen | ✓ |
| Ordner wählen | ↑/↓ in der Ordnerleiste | ✓ |
| Mail wählen, blättern | ↑/↓, Bild↑/Bild↓, Pos1/Ende | ✓ |
| Auswahl erweitern, alle | Shift+↑/↓, Strg+A | ✓ |
| Konversation auf-/zuklappen | →/← | ✓ |
| Mail im Fenster öffnen | Enter | ✓ |
| Neue Mail, Antworten, Allen antworten, Weiterleiten | Strg+N, Strg+R, Strg+Shift+R, Strg+L | ✓ |
| Archivieren, Spam, Kein Spam, Löschen, Endgültig löschen | A, J, Shift+J, Entf, Shift+Entf | ✓ |
| Gelesen/ungelesen, Markieren | M, S | ✓ |
| Verschiebe-Knöpfe | Alt+1 … Alt+9 | ✓ |
| Rückgängig | Strg+Z | ✓ |
| Suchen, Server mitsuchen, Suche beenden | Strg+F, Enter, Esc | ✓ |
| Ordnerleiste aus-/einblenden | F9 | ✓ |
| Einstellungen | Strg+, | ✓ |
| Hilfe zur Ansicht | F1 | ✓ |
| Menüs schließen, Ziehen abbrechen | Esc | ✓ |
| Rückfrage bestätigen/abbrechen | Enter / Esc | ✓ |
| Kürzel ändern | Einstellungen → Tastenkürzel (Aufnahme per Tastatur, Esc bricht ab) | ✓ (Knopf „Ändern“ braucht die Maus, siehe unten) |
| Ordnermenü (Ordner anlegen, umbenennen, löschen, „Als Konversationen anzeigen“), Kontomenü | Menütaste oder Shift+F10 in der Ordnerleiste, zweiter Druck: Konto | ✓ |
| Zeilenmenü der Liste, Spaltenmenü der einzeiligen Liste | Menütaste oder Shift+F10 in der Liste, zweiter Druck: Spalten | ✓ |
| Mailkopf „…“ (Text/HTML, Details, Kontakt hinzufügen) | Menütaste oder Shift+F10 in der Vorschau und im Mail-Fenster | ✓ |
| Menü „…“ der Aktionsleiste | F10 | ✓ |
| Knöpfe in Einstellungen und Dialogen | Tab erreicht nur Eingabefelder; Iced 0.14 hat keinen Tastaturfokus für Knöpfe | offen |

In offenen Menüs wählen ↑/↓, Pos1/Ende einen Eintrag, Enter führt ihn aus, Esc schließt (umgesetzt am
23.12.2026, Tests in `tests/actions.rs` und `tests/rich.rs`). Offen bleibt nur die letzte Zeile.
