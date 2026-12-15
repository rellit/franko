# 0011 – Sync-Engine und Cache

- **Status:** angenommen
- **Datum:** 2026-12-15
- **Meilenstein:** M03

## Kontext

Das Konzept legt fest (§ Technische Architektur):

- Die Oberfläche liest nur aus dem Cache.
- Je Konto gibt es eine Sync-Engine mit gedeckelter Zahl von Verbindungen: Push per IDLE auf dem Posteingang, NOTIFY für alle Ordner, sonst Abfrage.
- Erweiterungen werden genutzt, wenn der Server sie anbietet.
- Inhalte der letzten 30 Tage lädt Franko vorab, Anhänge nur auf Abruf.
- Aktionen wirken sofort im Cache und laufen über eine Offline-Warteschlange.

Offen blieben: wie die Verbindungen zusammenarbeiten, wo Datenbank und Inhalte liegen, was mit großen Mails geschieht und wie Fehler behandelt werden.

## Entscheidung

**Cache (`franko-store`)**

- SQLite (`rusqlite`, gebündelt) mit nummerierten Migrationen über `PRAGMA user_version`. Eine neuere Datenbank als das Programm wird nicht angefasst (`TooNew`).
- Tabellen `folders`, `messages` (UNIQUE `folder, uid`) und `queue`.
- ENVELOPE-Texte bleiben roh (RFC-2047-kodiert); dekodiert wird beim Anzeigen (M04).
- BODYSTRUCTURE steht als JSON-Baum in `messages.structure`.
- Inhalte liegen als Dateien, benannt nach SHA-256, und werden über Ordner hinweg geteilt. Geschrieben wird erst in eine temporäre Datei, dann umbenannt.
- Die Datenbank liegt im **Datenverzeichnis**, die Inhalte im **Cache-Verzeichnis** (`AppPaths`, ADR 0004). Inhalte dürfen verschwinden: Fehlt eine Datei, gilt die Mail als „nicht geladen“ und wird neu geholt.
- Die Datenbank enthält die Offline-Warteschlange. „Cache leeren“ (M14) muss diese erst abspielen.

**Verbindungen**

- Eine **Arbeitsverbindung** erledigt den Abgleich und alle Aktionen.
- Eine **Push-Verbindung** kommt nur dazu, wenn `max_connections` ≥ 2 ist (Standard 2) und der Server IDLE kann.
- Die Push-Verbindung meldet nur, *dass* sich ein Ordner geändert hat; abgeglichen wird über die Arbeitsverbindung. Mehr als diese zwei Verbindungen öffnet die Engine nie.
- Die Push-Verbindung schaltet NOTIFY ein, falls angeboten, dann EXAMINE INBOX und IDLE; nach 25 Minuten beginnt sie IDLE neu.
- Nach dem EXAMINE vergleicht die Engine UIDNEXT, HIGHESTMODSEQ und die Anzahl mit dem Cache. So geht keine Mail verloren, die zwischen Abgleich und Beginn von IDLE ankam.
- Mit `max_connections = 1` fragt Franko alle Ordner im Abfrageintervall ab. In Ruhe hält ein NOOP alle 10 Minuten die Arbeitsverbindung offen.

**Abgleich je Ordner**

1. **QRESYNC** (ENABLE QRESYNC, `EXAMINE … (QRESYNC (uidvalidity modseq 1:max))`): Löschungen und geänderte Flags kommen mit der Antwort auf EXAMINE.
2. **Nur CONDSTORE:** `UID FETCH 1:max (FLAGS) (CHANGEDSINCE m)` für Flags, `UID SEARCH UID 1:max` für Löschungen.
3. **Ohne beides:** `UID FETCH 1:max (FLAGS)` und Vergleich mit dem Cache; geschrieben wird nur, was sich geändert hat.

Danach holt die Engine neue Mails mit `UID FETCH n:* (… ENVELOPE BODYSTRUCTURE …)`. Die Antworten werden gestreamt und in Paketen zu 500 geschrieben.

Ändert sich UIDVALIDITY, leert die Engine den Ordner im Cache und baut ihn neu auf.

**Vorabladen**

- Inhalte der letzten `prefetch-days` Tage, je Mail bis 1 MiB.
- Größere Mails enthalten fast immer Anhänge („nur auf Abruf“) und kommen beim Öffnen (M04).

**Offline-Warteschlange**

- Wird nach dem Verbinden **vor** dem Abgleich abgespielt; sonst überschriebe der Server-Stand die Offline-Änderungen.
- Verworfen werden Aktionen:
  - deren Ordner fehlt,
  - deren UIDVALIDITY nicht mehr stimmt,
  - mit ungültigen Flags,
  - die fünfmal abgelehnt wurden.
- STORE auf eine gelöschte UID ist nach RFC 3501 kein Fehler und verpufft.

**Fehler**

- Bei Netzfehlern meldet die Engine „offline“ und versucht es erneut, erst nach 5 s, dann mit doppelter Pause bis höchstens 5 min.
- Bei abgelehnter Anmeldung und nicht vertrauenswürdigem Zertifikat wartet sie auf den Nutzer (neues Passwort oder ausdrücklicher neuer Versuch), statt den Server zu bestürmen.
- Kann ein einzelner Ordner nicht geöffnet werden (NO), wird er übersprungen.

**Tests**

- Der Mock-Server (`franko-imap`, Feature `testing`) führt ein Postfachmodell: UIDs, Mod-Sequenzen und ein Löschprotokoll.
- Er kann CONDSTORE, QRESYNC, IDLE, NOTIFY, SPECIAL-USE und LIST-EXTENDED; jede Erweiterung lässt sich einzeln abschalten.
- Er zählt Verbindungen und kann „unerreichbar“ werden.
- Dovecot-Tests (`tests/dovecot_sync.rs`, mit und ohne CONDSTORE/QRESYNC) laufen mit `docker compose` lokal und im CI-Job `integration`.

## Folgen

- Die Oberfläche bekommt nur Ereignisse (verbunden, offline, Ordner abgeglichen) und liest selbst aus dem Cache; der UI-Thread wartet nie auf das Netz.
- Zwei Verbindungen je Konto ist der Standard. Bei Anbietern mit engen Grenzen kann man auf 1 gehen und verliert dabei den Push.
- Messung mit 100 000 Mails (Release-Build): Erstabgleich ≈ 1,3 s, erneuter Abgleich 0,5–0,6 s, Speicherzuwachs ≤ 14 MiB, Cache ≈ 56 MiB (Einzelheiten in M03).
- Noch nicht umgesetzt:
  - Volltextindex FTS5 (M09)
  - Laden auf Abruf (M04)
  - Abonnieren in der Oberfläche (M07)
  - Bestätigen eines geänderten Zertifikats für ein bestehendes Konto (M14)
