# M03 – Sync-Engine & Cache

**Ziel:** Ordner und Mail-Header eines Kontos landen zuverlässig im lokalen Cache und bleiben aktuell; die App startet offline aus dem Cache.

**Voraussetzungen:** M02 · **Konzept:** Technische Architektur (Sync-Engine, Datenhaltung)

## Umfang

- `franko-store`: SQLite-Schema mit Migrationen (Konten, Ordner, Mails, Flags, Struktur, Blobs), Blob-Ablage für Inhalte und Anhänge.
- `franko-imap`: Sync-Engine je Konto als Tokio-Task; Verbindungsbudget (dauerhafte IDLE-Verbindung + Arbeitsverbindung, gedeckelt).
- `LIST … RETURN (SPECIAL-USE)`, Ordner abonnieren/anzeigen, Ordnerhierarchie mit Trennzeichen.
- Erstsync: UIDs, Header (ENVELOPE, BODYSTRUCTURE, FLAGS, Größe); Inhalte der letzten 30 Tage vorab (einstellbar), ältere bei Bedarf.
- Abgleich: CONDSTORE/QRESYNC, wenn vorhanden; sonst UID-Vergleich; UIDVALIDITY-Wechsel sauber behandeln.
- Push: IDLE auf dem Posteingang, NOTIFY für alle Ordner wenn verfügbar, sonst Polling im Intervall.
- Offline-Warteschlange für Aktionen (Schema und Abspiel-Mechanik; Aktionen selbst kommen in M08).
- Ereignisse an die UI über einen Kanal; die UI liest nur aus dem Cache.

## Abnahmekriterien

- [x] Neues Konto: alle abonnierten Ordner erscheinen mit Ungelesen-Zählern; Header aller Mails liegen im Cache. – Engine: `franko-imap/tests/sync.rs` `initial_sync_lists_folders_counts_headers_and_bodies` (Sonderordner, Hierarchie, mUTF-7-Namen, nicht abonnierte Ordner nicht abgeglichen, Kopfdaten aller Mails, Inhalte nur der letzten 30 Tage). Oberfläche: `franko-app/tests/folders_sync.rs` `folders_with_counters_then_offline_note` (Ordnerleiste mit Zählern 2 und 1, Baumreihenfolge aus `folders.rs`).
- [x] Mail, die per `APPEND` auf dem Server landet, erscheint innerhalb von 5 s im Cache (IDLE) bzw. im Polling-Intervall (Test). – `new_mail_arrives_via_idle_within_5s`: APPEND über eine zweite Sitzung, im Cache nach ≈ 22 ms; Abfrage: `polling_with_a_single_connection` (Intervall 1 s); NOTIFY für andere Ordner: `notify_pushes_changes_in_other_folders` (≈ 60–90 ms).
- [x] Flag-Änderung durch einen anderen Client wird übernommen (Test). – `flag_changes_with_qresync`, `flag_changes_with_condstore_only`, `flag_changes_without_condstore_and_qresync`: STORE über eine zweite Sitzung, dann Flags entfernen und Mail löschen, auch in einem Ordner ohne Push.
- [x] Neustart ohne Netz: Ordner und Header sind sofort da; beim Wiederverbinden wird nachsynchronisiert. – Engine: `restart_offline_keeps_cache_and_resumes_on_reconnect` (Cache auf der Platte, wachsende Pause 100 → 200 ms im Test, Abbruch mitten im Betrieb). Oberfläche: `restart_without_network_shows_cached_folders_at_once` (Ordner aus dem Cache nach ≈ 1,5 ms, Hinweis „Offline“, danach neue Mail nachgeladen).
- [x] UIDVALIDITY-Wechsel → Ordner wird neu aufgebaut, keine Geister-Mails (Test). – `uidvalidity_change_rebuilds_folder_without_ghosts`: Server vergibt die UIDs 1, 2 neu an andere Mails; der Cache entspricht danach genau dem Server.
- [x] Ohne CONDSTORE/QRESYNC funktioniert der Abgleich ebenfalls (Test gegen Dovecot-Port ohne die Erweiterungen). – `franko-imap/tests/dovecot_sync.rs` `dovecot_basic_sync_without_condstore_and_qresync` (Port 11143, IMAP4rev1 ohne CONDSTORE/QRESYNC/NOTIFY): Erstabgleich, neue Mail per IDLE (≈ 21 ms), Flag von außen, Löschung von außen, Neustart mit vollem Cache; lokal am 2026-12-15 mit `docker compose -f tests/docker-compose.yml up -d --wait` (Dovecot 2.4.5, Mailpit 1.35.1) und `cargo test -p franko-imap -p franko-smtp --features it -- --ignored --skip header_sync_100k`, viermal hintereinander grün. Gegenstück mit allen Erweiterungen: `dovecot_full_sync_push_and_uidvalidity` (Port 10993: IDLE ≈ 45 ms, NOTIFY für einen anderen Ordner, UIDVALIDITY nach DELETE/CREATE). Der erste Lauf zeigte eine zu strenge Wartebedingung im Test (Ordner „Temp“ ist kurz nach CREATE bzw. DELETE noch nicht bzw. nicht mehr im Cache); behoben mit `find_folder`. Gegen den Mock-Server ebenfalls grün (`sync_without_extensions_uses_lsub_and_uid_compare`, `flag_changes_without_condstore_and_qresync`).
- [x] Höchstens die konfigurierte Zahl Verbindungen pro Konto (Test zählt Verbindungen). – Der Mock-Server zählt gleichzeitige Verbindungen: `connection_budget_of_two_is_never_exceeded` (höchstens 2, insgesamt 2 trotz wiederholter Abgleiche und NOTIFY), `polling_with_a_single_connection` (höchstens 1).
- [x] Ordner mit 100.000 Mails: Erstsync der Header ohne Speicher-Explosion (Messung notiert). – `header_sync_100k` (`--ignored`, Release-Build, Linux), siehe Messung unten.

### Messung: 100.000 Mails

`cargo test --release -p franko-imap --test sync -- --ignored --nocapture header_sync_100k` auf dem Entwicklungsrechner (Linux, Mock-Server im selben Prozess, Mails ≈ 300 Byte, Budget 1 Verbindung):

| Server | Erstabgleich | Erneuter Abgleich (3 Flags, 1 Löschung) | Speicher-Spitze über Ausgangsstand | Cache auf der Platte |
| --- | --- | --- | --- | --- |
| mit QRESYNC | 1,3 s | 0,49 s | ≤ 14 MiB | 56 MiB |
| ohne CONDSTORE/QRESYNC | 1,2 s | 0,63 s | ≤ 12 MiB | 56 MiB |

Der Speicher wächst nicht mit der Ordnergröße: FETCH-Antworten werden gestreamt und in Paketen zu 500 geschrieben. Der „Ausgangsstand“ enthält den Mock-Server mit allen 100.000 Mails. Die VmHWM-Differenz ist deshalb eine obere Schranke für den Abgleich.

## Tests

Unit: Zustandsmaschine des Abgleichs mit simulierten Server-Antworten. Integration: Dovecot mit Seeds. Benchmark: Header-Import.

## Anwenderhilfe

`referenz/einstellungen.md` (Synchronisation), `hilfe/fehlerbehebung.md` (Verbindung, Offline).

## Offene Punkte

- Die Dovecot-Tests laufen lokal (siehe Kriterien); in CI (Job `integration`) laufen sie, sobald das GitHub-Repo da ist (M00).
- **Für Tim – manuelle Prüfung:** mit einem echten Konto starten, Ordner und Zähler mit dem Webmail vergleichen, eine Mail vom Handy schicken (Push), WLAN aus- und wieder einschalten.
- Laden auf Abruf (ältere Inhalte, Mails über 1 MiB) kommt mit dem Öffnen einer Mail in M04. Ordner abonnieren in der Oberfläche kommt mit „Alle Ordner anzeigen“ in M07. Ein geändertes Zertifikat für ein bestehendes Konto bestätigen und die Synchronisation einstellen (die Werte stehen schon in `settings.toml` und wirken) kommen mit den Kontoeinstellungen in M14.
- Entscheidungen zur Engine: [ADR 0011](../../adr/0011-sync-engine.md).
