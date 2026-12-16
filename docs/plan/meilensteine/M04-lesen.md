# M04 – Lesen: Ordnerbaum, Liste, Vorschau

**Ziel:** Mails lassen sich lesen: Ordnerbaum, virtualisierte Liste, Vorschau für Text-Mails, Anhänge, Quelltext und Mail im eigenen Fenster.

**Voraussetzungen:** M03, M01 (ADR 0005 Liste, Notiz Mehrfenster in `docs/plan/SPIKES.md`) · **Konzept:** Nachrichtenliste und Lesen, Ordnerbaum

## Umfang

- Ordnerbaum je Konto mit Kontokopf (Farbe, Name, Zähler), auf-/zuklappbar; Auswahl lädt die Liste.
- Virtualisierte Liste: zweizeilig (Layout nebeneinander), Ungelesen-Punkt, Absender, Datum, Betreff, Anhang-/Markierungs-Icon, Kontostreifen; Sortierung Datum/Absender/Betreff/Größe; Schnellfilter Ungelesen/Markiert/Anhang.
- Vorschau: Kopf (Von, An, Cc, Datum, Betreff, Konto-Chip), „Details“ (alle Header), „Quelltext“.
- `franko-mime`: Parsen mit `mail-parser`; `text/plain` inkl. `format=flowed`, Zitatebenen farbig, Links klickbar (Ziel in Statuszeile); `multipart/alternative` (vorerst Text bevorzugen, HTML ab M05); `message/rfc822` aufklappbar; alle Zeichensätze.
- Anhänge: Leiste mit Öffnen, Speichern unter, Alle speichern; Laden bei Bedarf.
- Lesen setzt `\Seen` (Verzögerung einstellbar), Gelesen-Status manuell umschaltbar (M).
- Doppelklick/Enter öffnet die Mail in eigenem Fenster mit Vor/Zurück.
- Tastatur: ↑/↓ in der Liste, Enter, Tab zwischen Bereichen.

## Abnahmekriterien

- [x] Liste mit 100.000 Einträgen scrollt flüssig; Ordnerwechsel aus dem Cache < 100 ms (Benchmark). – `franko-app/tests/reading.rs::list_100k` (Release, ignoriert in CI): Ordnerwechsel 39/75/40 ms (Datum/Absender/Ungelesen), Scrollen p95 0,26 ms je Schritt; virtualisierte Liste nach ADR 0005 (`ui/virtual_list.rs`, Unit-Tests).
- [x] Mail aus dem Cache anzeigen < 50 ms. – `list_100k`: 0,18 ms (Laden + Parsen).
- [x] Korpus-Test: alle Fixtures in `tests/fixtures/mails/` parsen ohne Panik; Betreff/Absender/Text stimmen mit Erwartungsdateien überein (UTF-7, ISO-2022-JP, RFC 2047, RFC 6532, kaputte Header). – `franko-mime/tests/corpus.rs` (16 Fixtures, dazu abgeschnittene Varianten ohne Panik).
- [x] `format=flowed` wird korrekt umbrochen, Zitatebenen 1–3 farbig (Snapshot). – `reading.rs::quote_levels_are_colored_and_flowed_text_is_joined` (Pixelprüfung der drei `quote-levels`-Farben im Headless-Bild, Snapshots `lesen-zitate`/`lesen-flowed` mit `FRANKO_SNAPSHOT_DIR`); Umbruch-Logik in `franko-mime` (Unit-Tests).
- [x] Anhang speichern erzeugt die Originaldatei byte-genau (Test). – `reading.rs::attachments_and_source_are_saved_byte_exact` (Einzeln, „Alle speichern“ mit Namenskonflikt).
- [x] Quelltext-Ansicht zeigt die Rohmail unverändert. – derselbe Test: Ansicht = Rohmail (Zeilenenden als LF), „Als Datei speichern“ byte-genau.
- [x] Mail im eigenen Fenster: Vor/Zurück folgt der Listenreihenfolge. – `reading.rs::mail_window_follows_list_order` (Knöpfe und ↑/↓, Esc schließt).
- [x] Gelesen-Status wird zum Server synchronisiert (Integration). – `reading.rs::list_preview_and_seen_sync` (Oberfläche → Warteschlange → MockServer, sofort/verzögert/M) und `franko-imap/tests/dovecot_sync.rs::dovecot_seen_sync_and_body_on_demand` (Dovecot, CI-Job „Integration“).

## Tests

Korpus- und Snapshot-Tests, UI-Headless für Navigation, Benchmarks für Liste und Anzeige.

## Anwenderhilfe

`erste-schritte/oberflaeche.md`, `lesen/mails-lesen.md`, `referenz/tastenkuerzel.md`.

## Offene Punkte

- MSRV steigt auf Rust 1.98 (`mail-parser` 1.0.6).
- Quelltext-Ansicht dekodiert ungültiges UTF-8 verlustbehaftet (Ersatzzeichen) und zeigt über 1 MB nur den Anfang; „Als Datei speichern“ bleibt byte-genau.
- Text in Vorschau und Quelltext ist noch nicht markierbar/kopierbar (Iced-Text kann keine Auswahl); Lösung mit dem HTML-Renderer in M05 prüfen, sonst eigenes Widget.
- „Öffnen“ legt Anhänge in einem Temp-Ordner ab, der nicht aufgeräumt wird (Aufräumen beim Beenden: M14).
- Bild-Vorschauen in der Anhangleiste und eine eigene Aktionsleiste im Mail-Fenster fehlen (M08 für Aktionen; Thumbnails offen).
- „Einstellungen → Lesen“ ist eine vorläufige Seite (Als gelesen markieren, Schrift für Textmails); die vollständigen Einstellungen kommen mit M14.
- Der Dovecot-Test lief lokal nicht (Docker ohne Kernelmodule nach Kernel-Update), nur in der CI.
