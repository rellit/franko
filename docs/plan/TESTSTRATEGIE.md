# Teststrategie

Ziel: Jedes Abnahmekriterium ist ein automatischer Test oder eine dokumentierte manuelle Prüfung. Logik liegt so, dass sie ohne UI und ohne Netz testbar ist.

## Ebenen

| Ebene | Was | Wo | Läuft |
| --- | --- | --- | --- |
| Unit | Reine Logik: Rollen, Threads, Aktionen/Undo, Sync-Zustände, MIME, Markdown, Zitate, Heuristiken | `crates/*/src` (`#[cfg(test)]`) | Jeder Push, alle Plattformen |
| Property | Parser und Zustandsmaschinen mit Zufallseingaben (`proptest`, Apache-2.0/MIT) | `franko-core`, `franko-mime` | Jeder Push |
| Korpus | Echte Mail-Strukturen als `.eml`: Zeichensätze, kaputte Header, verschachteltes MIME, HTML-Newsletter, signierte/verschlüsselte Mails | `tests/fixtures/mails/` | Jeder Push |
| Integration IMAP/SMTP | Gegen echte Server im Container: **Dovecot** (IMAP mit SPECIAL-USE, CONDSTORE, QRESYNC, MOVE, NOTIFY, IDLE) und **Mailpit** (SMTP mit API zur Prüfung) | `tests/integration/`, `#[ignore]` + Feature `it` | CI-Job auf Linux mit Service-Containern; lokal per `docker compose -f tests/docker-compose.yml up` |
| UI | Iced-0.14-Headless-Tests (Simulator) für Layout, Fokus, Tastenkürzel, Auswahl; Snapshot-Bilder für zentrale Screens | `crates/franko-app/tests/` | Jeder Push (Linux), Snapshots nur Linux |
| Performance | Benchmarks mit `criterion` (Apache-2.0/MIT): Liste mit 100.000 Mails, Ordnerwechsel, Parser, Threading | `benches/` | Nightly bzw. vor Release |
| Interop Krypto | Signierte/verschlüsselte Mails, erzeugt mit GnuPG, OpenSSL und Thunderbird; Test-Schlüssel ohne Wert | `tests/fixtures/crypto/` | Jeder Push |
| Manuell | Abnahme-Checklisten mit echten Konten (z. B. eigener Server, Gmail, Outlook.com, GMX, Posteo) | Meilenstein-Datei, Abschnitt „Manuelle Prüfung“ | Vor Abschluss des Meilensteins |

## Testumgebung (ab M02)

- `tests/docker-compose.yml` mit Dovecot und Mailpit. Dovecot so konfigurieren, dass sich Fähigkeiten gezielt abschalten lassen (z. B. ein zweiter Port ohne `MOVE`, ohne `CONDSTORE`, ohne `SPECIAL-USE`), damit Fallback-Pfade getestet werden.
- Testkonten und Postfächer werden pro Testlauf frisch angelegt (Seeds per IMAP `APPEND`).
- Zertifikate für TLS-Tests: selbstsignierte Test-CA in `tests/fixtures/tls/`, inklusive abgelaufener und falscher Hostnamen.
- Die Container sind Testwerkzeuge und werden nicht mit Franko ausgeliefert; ihre Lizenzen berühren die Lizenz-Policy daher nicht.

## Regeln

- Keine echten Mails oder Adressen Dritter in Fixtures. Fixtures selbst erzeugen oder anonymisieren.
- Tests dürfen kein Netz außer `localhost` nutzen. Abruf externer Inhalte wird gegen einen lokalen Test-HTTP-Server geprüft.
- Jeder gefundene Fehler bekommt zuerst einen fehlschlagenden Test.
- Flaky Tests werden nicht ignoriert, sondern repariert oder mit Issue markiert.
