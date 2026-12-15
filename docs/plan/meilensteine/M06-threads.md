# M06 – Threads

**Ziel:** Die Liste fasst Mails zu Konversationen zusammen, inklusive eigener Antworten aus Gesendet; die Vorschau zeigt den Verlauf.

**Voraussetzungen:** M04 · **Konzept:** Threads

## Umfang

- Threading in `franko-core` nach dem JWZ-Verfahren (`References`, `In-Reply-To`, Betreff als Fallback), lokal im Cache, über die Quellordner einer Rolle hinweg.
- Thread-Zeile: Teilnehmer, Betreff, Anzahl, letzte Aktivität, Ungelesen-Zahl; auf-/zuklappen per Klick oder Pfeil rechts/links.
- Eigene Antworten aus der Rolle Gesendet im Thread (markiert, abschaltbar).
- Vorschau einer Thread-Zeile: Verlauf untereinander, gelesene Mails eingeklappt, neueste offen.
- Threads pro Ordner abschaltbar.

## Abnahmekriterien

- [ ] JWZ-Testfälle (fehlende Eltern, Zyklen, „Re:/AW:/Fwd:“-Präfixe, gleiche Betreffs ohne Bezug) liefern die erwarteten Bäume (Unit).
- [ ] Neue Antwort per `APPEND` hängt sich in den bestehenden Thread (Integration).
- [ ] Eigene Antwort aus „Gesendet“ erscheint im Posteingangs-Thread, wenn die Option an ist, und nicht, wenn sie aus ist.
- [ ] Aktion auf zugeklappter Thread-Zeile (z. B. Gelesen) wirkt auf alle Mails des Threads in der Ansicht, nicht auf Mails in Gesendet.
- [ ] Threading von 100.000 Mails < 1 s (Benchmark).

## Tests

Unit (Fixtures für Threading), Integration, Benchmark.

## Anwenderhilfe

`lesen/threads.md`.

## Offene Punkte
