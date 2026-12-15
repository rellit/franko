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

- [ ] Liste mit 100.000 Einträgen scrollt flüssig; Ordnerwechsel aus dem Cache < 100 ms (Benchmark).
- [ ] Mail aus dem Cache anzeigen < 50 ms.
- [ ] Korpus-Test: alle Fixtures in `tests/fixtures/mails/` parsen ohne Panik; Betreff/Absender/Text stimmen mit Erwartungsdateien überein (UTF-7, ISO-2022-JP, RFC 2047, RFC 6532, kaputte Header).
- [ ] `format=flowed` wird korrekt umbrochen, Zitatebenen 1–3 farbig (Snapshot).
- [ ] Anhang speichern erzeugt die Originaldatei byte-genau (Test).
- [ ] Quelltext-Ansicht zeigt die Rohmail unverändert.
- [ ] Mail im eigenen Fenster: Vor/Zurück folgt der Listenreihenfolge.
- [ ] Gelesen-Status wird zum Server synchronisiert (Integration).

## Tests

Korpus- und Snapshot-Tests, UI-Headless für Navigation, Benchmarks für Liste und Anzeige.

## Anwenderhilfe

`erste-schritte/oberflaeche.md`, `lesen/mails-lesen.md`, `referenz/tastenkuerzel.md`.

## Offene Punkte
