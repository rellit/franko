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

- [x] Suche über 100.000 lokal indexierte Mails liefert Treffer in < 200 ms (Benchmark). – `franko-store/tests/search_100k.rs::search_100k` (Release, `--ignored`; 100 000 Mails mit Betreff und 120 Wörtern Text, sieben Anfragen: häufiges Wort, seltenes Wort, zwei Buchstaben, Umlaute, Feld + Wort, Wortgruppe, Adresse + `is:unread`; jede bestes von fünf Läufen < 200 ms, Assertion im Test). Gemessen auf dem Entwicklungsrechner (Linux): siehe Offene Punkte.
- [x] Jede Suchsprache-Klausel ist per Unit-Test abgedeckt; ungültige Eingaben werden als Freitext behandelt, nicht als Fehler. – `franko-store/src/search.rs::tests::each_clause_of_the_search_language` (Freitext, Wortgruppe, `from:`, `to:`, `subject:`, `has:attachment`, `is:unread`, jeweils FTS- und IMAP-Form), `clauses_combine_and_ignore_case_of_keys`, `invalid_input_is_free_text` (unbekannte Schlüssel, leere und falsche Werte, Anführungszeichen ohne Partner, nur Satzzeichen, Uhrzeiten wie `12:30`); gegen den Index `franko-store/src/tests.rs::search_index_heads_bodies_and_skips_encrypted`; in der App `franko-app/tests/search.rs::scope_chips_and_server_hits`.
- [x] Server-Suche findet eine Mail, deren Text nicht lokal liegt (Integration). – Dovecot `franko-imap/tests/dovecot_search.rs::dovecot_server_search_finds_text_that_is_not_cached` („full“ mit ESEARCH und „basic“; Mail älter als das Vorabladen, Text nur am Server, auch mit Umlaut und `from:`/`to:`); Mock `franko-imap/tests/sync.rs::server_search_finds_mails_whose_text_is_not_cached` (mit und ohne ESEARCH) und `server_search_offline_answers_at_once`; Befehl und Protokoll ohne Suchbegriff `franko-imap/src/sync/search.rs::tests::criteria_become_search_keys_and_never_reach_the_log`, ESEARCH-Antwort `proto.rs::tests::status_search_exists_vanished`; in der App mit Kennzeichnung `franko-app/tests/search.rs::scope_chips_and_server_hits`.
- [x] Suche ignoriert Groß-/Kleinschreibung und findet Wörter mit Umlauten und anderen Nicht-ASCII-Zeichen (Unicode-Normalisierung; Unit). – `search.rs::tests::case_and_unicode_are_folded` (großes ẞ, ß/ss, zusammengesetzte Zeichen in NFD, Ligatur ﬁ, Griechisch mit Akzent, CJK; Server-Kriterien bleiben wie eingegeben), `highlight_maps_folded_matches_back` (Hervorhebung zurück auf den Originaltext), gegen den Index `search_index_heads_bodies_and_skips_encrypted` („größe“ findet „GRÖSSE“, „marz“ findet den kodierten Betreff „März“).
- [x] Verschlüsselte Inhalte werden nicht indexiert (Test). – `franko-store/src/tests.rs::search_index_heads_bodies_and_skips_encrypted` (PGP-Inline: Wort aus dem Text nicht auffindbar, Betreff schon), Erkennung `franko-mime/src/parse.rs::tests::encrypted_mails_are_recognized` (PGP/MIME, S/MIME enveloped-data, PGP-Inline; S/MIME signed-data und Klartext werden indexiert).
- [x] Esc leert die Suche und stellt die vorherige Liste mit Auswahl wieder her. – `franko-app/tests/search.rs::escape_restores_the_previous_list_and_selection` (Mehrfachauswahl im gemeinsamen Posteingang, Suche, Treffer in der Vorschau, Esc: Feld leer, dieselbe Liste sofort und nach dem Neuladen, dieselbe Auswahl, Vorschau nicht mehr beim Treffer; anderer Ordner beendet die Suche ohne Rückkehr).

## Tests

Unit (Parser der Suchsprache), Integration (Server-Suche), Benchmark.

## Anwenderhilfe

`ordnen/suche.md`, `referenz/tastenkuerzel.md`.

## Offene Punkte

- **Suchfeld** sitzt wie im Konzept und in der Hilfe rechts in der Aktionsleiste, nicht „über der Liste“; die Filter-Chips stehen über den Treffern. Den Bereich „aktuelle Rolle“ deckt **Dieser Ordner** ab (in einer Rolle alle zugeordneten Ordner). **Dieses Konto** im gemeinsamen Posteingang: Konto der gewählten Mail, sonst das erste.
- **Normalisierung:** Groß/klein, Akzente und ß/ss sind egal (`marz` findet „März“), „ue“ ist nicht „ü“. Lokal zählen Wortanfänge (`rech` → „Rechnung“), Wortgruppen exakt; der Server vergleicht nach RFC 3501 als Teilzeichenkette und findet deshalb manchmal mehr. Steht so in der Hilfe.
- **Server-Suche** fragt nur verbundene Konten und nur Ordner, in denen Inhalte fehlen; nach 600 ms Tipp-Pause oder sofort mit Enter, höchstens 50 Ordner, 20 s insgesamt. Treffer ohne Kopf im Cache fallen weg; Markiert/Anhang/Zeitraum gelten für Server-Treffer über die Kopfdaten im Cache. Lehnt der Server ab (z. B. `BADCHARSET`), fehlen nur seine Treffer; das Log nennt keinen Suchbegriff.
- **Hervorhebung** nutzt das Token `warningBackground`; ein eigenes Token (`highlight`) kann das Design nachziehen. Die HTML-Ansicht wird nicht markiert (Blitz), nur Betreff und Textfassung – Hilfe sagt es.
- **Zeitraum** bietet feste Spannen (7, 30, 365 Tage); eine freie Datumsauswahl folgt bei Bedarf.
- **Treffer** stehen einzeln, nicht als Konversationen.
- **Indexierung** läuft im Hintergrund nach Start, Abgleich, neuem Inhalt und Leerlauf (500 Mails je Schritt, immer nur ein Lauf). Ein Fortschritt für den ersten großen Index wird nicht angezeigt (`index_backlog()` steht dafür bereit).
- **Esc** aus einem offenen Auswahlmenü (Bereich, Zeitraum, Konto) schließt das Menü und beendet zugleich die Suche: Iced meldet die Taste nur als verbraucht, nicht von wem.
- **Benchmark** läuft nicht in CI (Release, `--ignored`). Messung am 16.12.2026 auf dem Entwicklungsrechner (Linux, Release): 100 000 Mails in 8,2 s indexiert; „rechnung“ 106 ms, „rechnung17“ 41 ms, „re“ 67 ms, „größe zürich“ 149 ms, „from:anna angebot“ 78 ms, Wortgruppe 31 ms, `to:… is:unread` 67 ms. Auf langsamer Hardware und mit sehr vielen Treffern liegt die Spitze nahe an der Grenze; die Zeit steckt im Sortieren großer Treffermengen, nicht im Index.

