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

- [ ] Neues Konto: alle abonnierten Ordner erscheinen mit Ungelesen-Zählern; Header aller Mails liegen im Cache.
- [ ] Mail, die per `APPEND` auf dem Server landet, erscheint innerhalb von 5 s im Cache (IDLE) bzw. im Polling-Intervall (Test).
- [ ] Flag-Änderung durch einen anderen Client wird übernommen (Test).
- [ ] Neustart ohne Netz: Ordner und Header sind sofort da; beim Wiederverbinden wird nachsynchronisiert.
- [ ] UIDVALIDITY-Wechsel → Ordner wird neu aufgebaut, keine Geister-Mails (Test).
- [ ] Ohne CONDSTORE/QRESYNC funktioniert der Abgleich ebenfalls (Test gegen Dovecot-Port ohne die Erweiterungen).
- [ ] Höchstens die konfigurierte Zahl Verbindungen pro Konto (Test zählt Verbindungen).
- [ ] Ordner mit 100.000 Mails: Erstsync der Header ohne Speicher-Explosion (Messung notiert).

## Tests

Unit: Zustandsmaschine des Abgleichs mit simulierten Server-Antworten. Integration: Dovecot mit Seeds. Benchmark: Header-Import.

## Anwenderhilfe

`referenz/einstellungen.md` (Synchronisation), `hilfe/fehlerbehebung.md` (Verbindung, Offline).

## Offene Punkte
