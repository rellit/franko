# M09 – Suche

**Ziel:** Mails lassen sich schnell finden – lokal über den Cache, auf Wunsch zusätzlich am Server.

**Voraussetzungen:** M08 · **Konzept:** Nachrichtenliste und Lesen (Suche)

## Umfang

- Volltextindex im Cache (SQLite FTS5) über Absender, Empfänger, Betreff und Text der lokal vorhandenen Inhalte; Indexierung im Hintergrund.
- Suchfeld über der Liste (Strg/Cmd+F); Bereich: aktueller Ordner, aktuelle Rolle, Konto, alle Konten.
- Filter-Chips: Ungelesen, Markiert, Mit Anhang, Zeitraum, Konto.
- Kurzsyntax laut Konzept: `from:`, `to:`, `subject:`, `has:attachment`, `is:unread`; Anführungszeichen für Wortgruppen. Datumsfilter laufen über den Zeitraum-Chip.
- Server-Suche (`UID SEARCH`, mit `ESEARCH` wenn verfügbar) für nicht lokal vorhandene Inhalte; Ergebnisse werden nachgeladen und markiert.
- Treffer hervorheben in Liste und Vorschau.

## Abnahmekriterien

- [ ] Suche über 100.000 lokal indexierte Mails liefert Treffer in < 200 ms (Benchmark).
- [ ] Jede Suchsprache-Klausel ist per Unit-Test abgedeckt; ungültige Eingaben werden als Freitext behandelt, nicht als Fehler.
- [ ] Server-Suche findet eine Mail, deren Text nicht lokal liegt (Integration).
- [ ] Suche ignoriert Groß-/Kleinschreibung und findet Wörter mit Umlauten und anderen Nicht-ASCII-Zeichen (Unicode-Normalisierung; Unit).
- [ ] Verschlüsselte Inhalte werden nicht indexiert (Test).
- [ ] Esc leert die Suche und stellt die vorherige Liste mit Auswahl wieder her.

## Tests

Unit (Parser der Suchsprache), Integration (Server-Suche), Benchmark.

## Anwenderhilfe

`ordnen/suche.md`, `referenz/tastenkuerzel.md`.

## Offene Punkte
