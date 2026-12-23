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

- [x] JWZ-Testfälle (fehlende Eltern, Zyklen, „Re:/AW:/Fwd:“-Präfixe, gleiche Betreffs ohne Bezug) liefern die erwarteten Bäume (Unit). — `franko-core` `thread::tests::{chain_by_references_and_in_reply_to, missing_parents, cycles_do_not_hang_and_stay_together, reply_prefixes_without_headers_use_the_subject, same_subject_without_relation_stays_apart, replies_only_join_the_oldest, duplicate_message_ids_share_a_thread, order_newest_thread_first_replies_by_date, subjects_and_ids}`; `References` aus `BODY[HEADER.FIELDS (REFERENCES)]`: `franko-imap` `proto::tests::fetch_references_section`, Cache: `franko-store` `references_are_stored_for_threads`.
- [x] Neue Antwort per `APPEND` hängt sich in den bestehenden Thread (Integration). — Dovecot: `franko-imap/tests/dovecot_sync.rs::dovecot_append_reply_joins_thread` (CI-Job „integration“); Oberfläche gegen den Mock-Server: `franko-app/tests/threads.rs::appended_reply_joins_the_thread` (Konversation rückt nach oben, Verlauf in der Vorschau wird nachgeführt).
- [x] Eigene Antwort aus „Gesendet“ erscheint im Posteingangs-Thread, wenn die Option an ist, und nicht, wenn sie aus ist. — `threads.rs::own_replies_in_inbox_thread_and_option_off`; Markierung **Gesendet** in der aufgeklappten Liste: `threads.rs::expand_and_collapse`.
- [x] Aktion auf zugeklappter Thread-Zeile (z. B. Gelesen) wirkt auf alle Mails des Threads in der Ansicht, nicht auf Mails in Gesendet. — `threads.rs::seen_on_collapsed_thread_spares_sent` (Gelesen und zurück, Flags am Server geprüft); automatisches Gelesen im Verlauf: `threads.rs::preview_shows_the_history`.
- [x] Threading von 100.000 Mails < 1 s (Benchmark). — `franko-core` `thread::tests::threading_100k` (Release, ignoriert): 86 ms; ganze Ansicht aus dem Cache als Konversationen (`reader::load_threaded`, IDs + Thread-Zeilen + JWZ + Gruppieren): `franko-app/tests/reading.rs::list_100k` 290 ms.

## Tests

Unit (Fixtures für Threading), Integration, Benchmark.

## Anwenderhilfe

`lesen/threads.md`.

## Offene Punkte

- **Ordnerwechsel mit Konversationen – erledigt (23.12.2026):** Bei 100.000 Mails 90–95 ms statt rund 310 ms. Der Cache führt die Konversationsnummer jeder Mail (`mails.thread`, Migration 7, `franko-store/src/threads.rs`) und pflegt sie beim Schreiben; die Ansicht gruppiert nur noch (`thread::group`). `stored_threads_match_the_full_algorithm` vergleicht das Ergebnis über 20 Zufallsreihen mit dem vollen Algorithmus. Dabei vereinheitlicht: Eine Antwort ohne Verweise schließt sich bei gleichem Betreff auch einer Konversation an, deren Ausgangsmail fehlt; vorher blieb sie allein.
- **Vorhandene Caches:** Mails, die vor M06 im Cache lagen, haben keine `References` (Migration 3 fügt nur die Spalte hinzu). Sie werden über `In-Reply-To` und den Betreff zugeordnet, bis der Cache neu aufgebaut wird. Vor 1.0 ohne Folgen.
- **Aktionen:** Auf einer zugeklappten Konversation gibt es bisher nur **Gelesen** (Knopf, **M**). Archivieren, Verschieben, Spam und Löschen folgen mit M08 und nutzen `ThreadEntry::targets()` (ohne eigene Antworten).
- **Ungelesen-Zahl:** Das Mockup zeigt sie nicht ausdrücklich; die Zeile zeigt den Punkt und, wenn nur ein Teil ungelesen ist, „N neu“ neben der Anzahl.
- **Vorschau:** Der Verlauf zeigt jede Mail als Text (Zitate, Links); die HTML-Fassung gibt es für eine einzelne Mail (aufklappen und auswählen oder Symbol „Im eigenen Fenster öffnen“). Antworten-Knöpfe unter der offenen Mail folgen mit M10.
- **Kontextmenü:** Iced hat kein natives Kontextmenü; das Menü erscheint als Karte direkt unter dem Ordner (Rechtsklick öffnet, Klick auf den Eintrag oder Esc schließt). Weitere Einträge (Konto: Sonderordner …) folgen mit M07.
